'use strict';
const $=id=>document.getElementById(id);
const review=location.pathname==='/performance';
const money=x=>Number(x)>0&&Number(x)<.01?'<0.01':Number(x).toLocaleString('en-US',{maximumFractionDigits:2});
const percent=x=>{
 const n=Number(x)/100;
 const threshold=Number(config?.target_bps)/100;
 if(n>threshold&&Number(n.toFixed(2))===threshold)return n-threshold<0.00005?'>'+threshold.toFixed(2)+'%':n.toFixed(4)+'%';
 return n.toFixed(2)+'%';
};
const time=t=>new Date(t).toISOString().slice(0,16).replace('T',' ')+' UTC';
const asset=a=>a.code==='USDC'&&!a.issuer.startsWith('GA5ZSE')?'USDC*':a.code;
const label=r=>asset(r.base)+' / '+asset(r.quote);
const svg=(tag,attrs,parent=$('map'))=>{
 const el=document.createElementNS('http://www.w3.org/2000/svg',tag);
 for(const [k,v] of Object.entries(attrs))el.setAttribute(k,v);
 parent.append(el);return el;
};
function add(parent,tag,value,cls){
 const el=document.createElement(tag);if(cls)el.className=cls;
 if(value!=null)el.textContent=value;parent.append(el);return el;
}
let replayRequest;
async function request(url,data,signal){
 const res=await fetch(url,data?{method:'POST',signal,headers:{'Content-Type':'application/json'},body:JSON.stringify(data)}:{});
 if(!res.ok)throw Error(res.status===409||res.status===429?'Analysis is busy. Retry in a moment.':'This observation is unavailable. Refresh or open the archived demo.');
 const obj=await res.json();
 if(obj.execution_authorized!==false||obj.network!=='MAINNET')throw Error('Unexpected dataset.');
 return obj;
}
let previousScan,lastAttempt=0,polling=false;
let scan,plan,config,focus,report,busy=false,dirty=false,hosted=true,archived=false;
const market=k=>scan.rows.find(r=>r.pair_id===k);
const allocation=k=>plan.rows.find(r=>r.pair_id===k);
const ok=r=>['INTACT','RESTORED'].includes(r.state);
const outcome={INTACT:'Within limit',RESTORED:'Restored',UNMET:'Beyond budget',DEFERRED:'Deferred'};
const pct=x=>{
 if(x==null)return '—';
 const n=Number(x);
 if(n>0&&n<0.0001)return '<0.0001%';
 if(n<100&&n>99.9999)return '>99.9999%';
 return n>99.9&&n<100||n>0&&n<0.1?n.toFixed(4)+'%':money(x)+'%';
};
const objectives={
 capital:'Maximize passing markets with the fewest slices.',
 coverage:'Maximize passing markets, then strengthen the tightest funded margins.',
 robust:'Stress prices by ±20% and apply the worst recent depth drop. Add a spare slice where possible.',
 demand:'Prioritize observed trading activity. Priority can change the simulation. A funding review requires a stated reason and sufficient evidence.'
};
let graph,markets;
function settings(){
 const demand=$('objective').value==='demand';
 for(const id of ['priority','turnover']){
  $(id).parentElement.hidden=!demand;
  $(id).disabled=busy||!demand;
 }
 $('policy').textContent=objectives[$('objective').value];
 const old=$('priority').value,scope=$('issuer').value;
 $('priority').replaceChildren(new Option('No override',''));
 if(graph)for(const {a,b,pair_id:k} of graph.edges){
  if(scope==='all'||scope===a||scope===b)$('priority').add(new Option(label(markets.find(m=>m.pair_id===k)),k));
 }
 if([...$('priority').options].some(o=>o.value===old))$('priority').value=old;
 const allow=demand&&!!$('priority').value;
 $('mandate').parentElement.hidden=!allow;$('mandate').disabled=!allow||busy;
 if(!allow)$('mandate').value='';
}
function changeScope(id){
 if(busy)return;
 $('priority').value='';$('issuer').value=id;settings();run(review);
}
function impact(root,x,replay){
 const box=add(root,'div',null,'impact');
 add(box,'h3',replay?'One hour later · incremental impact':'What changes if you fund this plan?');
 const line=add(box,'div',null,'stats');
 const show=(v,digits=2)=>v==null?'—':Number(v).toLocaleString('en-US',{maximumFractionDigits:digits});
 for(const [k,v] of [
 ['Extra passes',x.extra_passes],
 ['Volume gain · pp',show(x.incremental_coverage_pp,5)],
 ['USDC / extra pass',show(x.capital_per_extra_pass_usdc)],
 ['Saved vs equal · USDC',show(x.mean_capital_saved_vs_equal_usdc)]
 ])add(add(line,'div',k),'strong',v);
 add(box,'p','Versus no funding. Volume gain uses '+x.volume_hours+' complete '+(replay?'hours':'snapshots')+' and is in percentage points. Capital saved compares deposits with equal split.','hint');
 add(box,'p','Modeled trading cost reduction '+show(x.mean_probe_savings_usdc,5)+' USDC'+(replay?' per hour tested':'')+' · '+show(x.probe_savings_per_1000_usdc,5)+' per 1,000 USDC deployed. One independent trade each way per market at nominal prices. No realized savings or returns.','hint');
}
function insights(){
 const e=$('insight');e.replaceChildren();
 const stats=add(e,'div',null,'stats');
 for(const [k,v] of [['Budget used',pct(plan.utilization_pct)],['USDC / recovery',plan.cost_per_recovery?money(plan.cost_per_recovery):'—'],['Volume covered',pct(plan.volume_coverage_pct)],['Exposed · USDC',plan.shock_exposed_usdc==null?'—':money(plan.shock_exposed_usdc)]]){
  add(add(stats,'div',k),'strong',v);
 }
 add(e,'p','Volume observed in '+plan.markets_observed+' of '+plan.rows.length+' markets over up to six hours. Exposure counts funded capital missing the limit under at least one observed hourly depth change. No probability forecast.','hint');
 impact(e,plan.impact,false);
 add(e,'h3','Minimum USDC by coverage');
 const steps=add(e,'div',null,'steps');
 for(const x of plan.frontier){
  const point=add(steps,'div');
  add(point,'strong',money(x.spent_usdc));
  add(point,'span',x.covered+' / '+plan.rows.length+' pass');
  const bar=add(point,'meter');bar.max=plan.rows.length;bar.value=x.covered;bar.setAttribute('aria-label',x.covered+' passing markets');
 }
 add(e,'p','Lowest slice count at this budget, before extra buffers, priority or demand filters.','hint');
}
function map(){
 const root=$('map');root.replaceChildren();
 const {nodes,edges}=scan.liquidity_map;
 const coords={'XLM':[166,95],'yXLM':[60,53],'USDC':[331,147],'USDC*':[448,57],
 'USDx':[453,235],'AQUA':[164,228],'BLND':[56,268],'LSP':[248,287],'SSLX':[301,42]};
 const pos=id=>coords[asset(nodes.find(n=>n.id===id).asset)];
 const rad=n=>n.pairs.length>2?34:26;
 for(let i=0;i<17;i++){
  const r=41+i*6;
  svg('path',{d:Array.from({length:101},(_,j)=>{
   const a=j*Math.PI/50,v=r*(1+.09*Math.cos(4*a+i*.055)+.1*Math.sin(3*a));
   return (j?'L':'M')+(254+1.63*v*Math.cos(a))+','+(166+v*Math.sin(a));
  }).join(' '),stroke:'#86bbfd','stroke-width':.7,opacity:.17,fill:'none'});
 }
 for(const e of edges){
  const [x1,y1]=pos(e.a),[x2,y2]=pos(e.b);
  const r=allocation(e.pair_id);
  const line=svg('line',{x1,x2,y1,y2,stroke:!r?'#8b9ab0':r.state==='INTACT'?'#6de1c3':'#ffb366',
   'stroke-width':focus?.pairs.includes(e.pair_id)?5:3,opacity:!focus||focus.pairs.includes(e.pair_id)?1:.3});
  svg('title',{},line).textContent=label(market(e.pair_id))+(r?' · '+percent(r.before_bps):' · Outside scope');
 }
 for(const n of nodes){
  const [x,y]=pos(n.id),g=svg('g',{transform:'translate('+x+' '+y+')',role:'button',tabindex:0,
    'aria-label':'Inspect '+asset(n.asset),'aria-pressed':n===focus,class:n===focus?'active':''});
  svg('circle',{r:rad(n)+5,fill:'#a2ccff',opacity:.14},g);
  svg('circle',{r:rad(n),fill:n.pairs.length>2?'#1b51d2':'#17375b',stroke:'#88b7f6','stroke-width':1.3},g);
  svg('text',{y:5},g).textContent=asset(n.asset);
  function select(){changeScope(focus===n?'all':n.id);}
  g.onclick=select;g.onkeydown=e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();select();}};
 }
 const pairs=focus?focus.pairs:plan.rows.map(r=>r.pair_id);
 $('focus').textContent=(focus?asset(focus.asset)+' · ':'')+pairs.filter(k=>allocation(k).state!=='INTACT').length+' of '+pairs.length+' pools above limit in orange · '+(focus?'Full budget reassigned':'Select an issuer to reallocate');
 $('mapnote').textContent=plan.exit_pct+'% exit · before funding';
}
function tableRow(parent,heads,values,button=false){
 const el=add(parent,button?'button':'div',null,'table'+(values?'':' head'));
 heads.forEach((h,i)=>{
  const cell=add(el,'span');
  if(i&&values)add(cell,'small',h);
  cell.append(values?values[i]:h);
 });return el;
}
const titles={capital:'Capital efficiency',coverage:'Max coverage',robust:'Resilience',demand:'Market impact'};
const actions={CHECK_VENUE:'Verify alternative venue depth',HOLD:'Hold · already passes',FUND:'Consider the modeled deposit',REVIEW_LIMIT:'Revisit the budget or limit',CHECK_DEMAND:'Review demand evidence',DEFER:'Defer within this budget'};
const flags={NO_PRIOR:'No prior hour',COST_UP:'Cost rose ≥10 bps',NEW_BREACH:'New breach',DEPTH_DROP:'Depth fell ≥5%',STABLE:'No trigger'};
const vault='depthatlas.scenarios.v1';
function savedPlans(){
 try{
  const data=JSON.parse(localStorage.getItem(vault)||'[]');
  return Array.isArray(data)?data.filter(x=>x&&x.version===1&&typeof x.name==='string'&&x.params&&x.params.objective in titles&&Array.isArray(x.rows)&&x.rows.every(y=>y&&typeof y.pair_id==='string')&&Number.isSafeInteger(x.at)&&x.at>0&&x.at<9e12).slice(0,12):[];
 }catch{return []}
}
function sameScenario(p,q){
 return ['dataset','asset_id','trade_usdc','budget_usdc','target_bps','objective','priority_pair','exit_pct','min_turnover_pct'].every(k=>p[k]===q[k]);
}
function storeList(items){
 try{localStorage.setItem(vault,JSON.stringify(items));return true}
 catch{$('saved-note').textContent='Browser storage is unavailable. Use Plan JSON to keep this analysis.';return false}
}
function savePlan(){
 if(!scan||dirty||busy)return;
 const items=savedPlans();
 if(items.length>=12){$('saved-note').textContent='12 scenarios saved. Remove one to add another.';return}
 const name=$('scenario-name').value.trim()||((focus?asset(focus.asset):'All')+' · '+titles[config.objective]);
 const rows=plan.rows.map(({pair_id,before_bps,spent_usdc,met})=>({pair_id,before_bps,spent_usdc,met}));
 const snapshot={version:1,params:config,at:scan.frame.observed_ms,id:scan.report_id,name,rows,covered:plan.covered,spent:plan.spent_usdc};
 if(storeList([snapshot,...items])){
    $('scenario-name').value='';$('saved-note').textContent='Saved in this browser only. Reopen to reprice with the latest available observation.';savedList();
 }
}
function restore(item){
 if(busy||!scan)return;
 const p=item.params;
 if(![...$('issuer').options].some(o=>o.value===p.asset_id))return;
 for(const [k,v] of Object.entries({issuer:p.asset_id,trade:p.trade_usdc,budget:p.budget_usdc,limit:Number(p.target_bps)/100,exit:p.exit_pct,objective:p.objective,turnover:p.min_turnover_pct??1}))$(k).value=v;
 settings();$('priority').value=p.priority_pair||'';
 if(!$('controls').reportValidity()){clearResults();dirty=true;return}
 archived=p.dataset==='bundle';
 $('saved-note').textContent='Repricing '+item.name+' · '+time(item.at);
 run(review);
}
function savedList(){
 const root=$('saved-list');root.replaceChildren();
 for(const [i,item] of savedPlans().entries()){
   const p=item.params,card=add(root,'article');
   add(card,'strong',item.name);
   add(card,'p',time(item.at)+' · '+(p.dataset==='history'?'Recorded':'Archive')+' · '+p.asset_id.split(':')[0]+' · '+titles[p.objective]+' · '+money(p.budget_usdc)+' USDC cap · '+p.exit_pct+'% exit');
   add(card,'p','Saved '+item.covered+' / '+item.rows.length+' passing · '+money(item.spent)+' USDC allocated');
   if(sameScenario(p,config)&&plan.rows.length===item.rows.length&&plan.rows.every((x,j)=>x.pair_id===item.rows[j].pair_id)){
    const diff=Number(plan.spent_usdc)-Number(item.spent);
    const changed=plan.rows.filter((r,j)=>r.met!==item.rows[j].met);
    add(card,'p',item.at===scan.frame.observed_ms?'Same recording.':('Current minus saved · '+money(diff)+' USDC · '+(plan.covered-item.covered)+' passes · '+changed.length+' markets changed status'));
    const more=add(card,'details');add(more,'summary','Compare market changes');
    plan.rows.forEach((r,j)=>{
      const was=item.rows[j];
      add(more,'p',label(market(r.pair_id))+' · before funding '+percent(was.before_bps)+' → '+percent(r.before_bps)+' · deposit '+money(was.spent_usdc)+' → '+money(r.spent_usdc)+' USDC');
    });
   }else add(card,'p','Different settings or scope. Reopen for a matched comparison.');
   const controls=add(card,'div',null,'actions');
   add(controls,'button','Reopen & reprice').onclick=()=>restore(item);
   add(controls,'button','Remove').onclick=()=>{
    const items=savedPlans();
    if(items[i]?.id!==item.id){savedList();return}
    items.splice(i,1);if(storeList(items))savedList();
   };
 }
}
function treasury(){
 const d=scan.treasury,root=$('strategies');root.replaceChildren();
 const heads=['Policy','USDC allocated','Nominal pass','Stress pass','Volume covered'];
 tableRow(root,heads);
 for(const x of d.strategies){
   const of=n=>n+' / '+plan.rows.length;
   const line=tableRow(root,heads,[titles[x.objective],money(x.spent_usdc),of(x.nominal),of(x.stressed),pct(x.volume_coverage_pct)],true);
   line.classList.toggle('selected',x.objective===config.objective);
   line.onclick=()=>{
     if(busy)return;
     if(x.objective==='demand'&&config.objective!=='demand'){$('turnover').value=1;$('priority').value=''}
     $('objective').value=x.objective;settings();run(review);
   };
 }
 add(root,'p','Select a policy to apply it. Common stress uses ±20% price moves and the worst recent depth drop. Volume uses nominal prices. Demand floor '+pct(d.demand_floor_pct)+' · priority '+(d.priority||'none')+'.','hint');
 const queue=$('queue');queue.replaceChildren();
 add(queue,'h3',d.prior_ms?d.alerts+' review alerts · previous hour':'No comparable prior hour');
 add(queue,'p','Change in native depth and unfunded two-way cost since '+(d.prior_ms?time(d.prior_ms):'the missing hourly observation')+'. Flags mark a new breach, a depth decline of 5% or more, or a cost increase of 10 bps or more.','hint');
 const rank=x=>x.warning!=='STABLE'&&x.warning!=='NO_PRIOR'?0:x.action==='CHECK_VENUE'?1:2;
 for(const r of [...d.rows].sort((a,b)=>rank(a)-rank(b))){
   const card=add(queue,'article',null,'decision');
   add(card,'strong',label(market(r.pair_id)));
   add(card,'span',flags[r.warning],rank(r)===0?'miss':'');
   add(card,'span',r.depth_change_pct==null?'—':pct(r.depth_change_pct)+' depth · '+money(r.cost_change_bps)+' bps');
   add(card,'span',actions[r.action]+' · '+money(r.spent_usdc)+' USDC');
 }
 savedList();
}
$('save-plan').onclick=savePlan;

function venueReview(){
 const root=$('venue-review'),v=scan.venue_review;
 root.replaceChildren();
 add(root,'div','STELLAR  /  BEFORE FUNDING','kicker');
 add(root,'h3','Could another venue cover the trade?');
 add(root,'p',archived?'The fixed archive has no paired order books. Only native reserves are priced here.':
  'Book depth covers both directions for '+v.book_complete+' / '+v.rows.length+' markets. Review '+money(v.review_capital_usdc)+' USDC of proposed deposits where alternative quotes meet the limit in both directions.');
 add(root,'p','The withdrawal affects the native pool only. Compare single-venue trades against the native reference price in each direction. The book is a separate observation, up to 50 levels per side. Quotes can disappear. This check leaves the native plan and replay unchanged.','hint');
 const heads=['Market','Native buy / sell','Book buy / sell','Best buy / sell','Review'];
 tableRow(root,heads);
 const value=x=>x==null?'—':percent(x);
 const both=(x,y)=>value(x)+' / '+value(y);
 for(const r of v.rows){
  const b=r.book;
  const line=tableRow(root,heads,[label(market(r.pair_id)),both(r.native_buy_bps,r.native_sell_bps),both(b.buy_bps,b.sell_bps),
    r.buy_on+' / '+r.sell_on,r.review_deposit?'Check funding':r.met_without_deposit?'Within limit':'Above limit'],true);
  line.lastChild.className=r.review_deposit?'miss':r.met_without_deposit?'pass':'';
  line.onclick=()=>{
    for(const node of root.querySelectorAll('button'))node.classList.toggle('selected',node===line);
    const e=$('venue-detail');e.replaceChildren();
    add(e,'strong',label(market(r.pair_id))+' · Best observed buy / sell cost '+both(r.best_buy_bps,r.best_sell_bps));
    add(e,'p','SDEX · '+b.status.replaceAll('_',' ')+(b.ledger?' · '+b.bids+' bids / '+b.asks+' asks · Ledger '+b.ledger+' · '+time(b.observed_ms):''));
    if(b.ledger){
     const link=add(e,'a','Check the current Horizon book ↗');link.href=b.source;link.target='_blank';link.rel='noopener noreferrer';
    }
    if(r.review_deposit)add(e,'p','Review the '+money(allocation(r.pair_id).spent_usdc)+' USDC deposit. Check whether the alternative will still be available.','miss');
    for(const pool of r.soroban){
      const box=add(e,'div',null,'venue-pool');
      const a=add(box,'a',(pool.venue==='aquarius'?'Aquarius':'Soroswap')+' · Ledger '+pool.ledger+' ↗');
      a.href='https://stellar.expert/explorer/public/contract/'+pool.id;a.target='_blank';a.rel='noopener noreferrer';
      add(box,'p',money(pool.x)+' '+asset(market(r.pair_id).base)+' / '+money(pool.y)+' '+asset(market(r.pair_id).quote)+' · '+(pool.fee==null?'Unknown fee':pool.fee+' bps fee'));
      if(pool.fee_on_input){
       const f=p=>both(p.buy_bps,p.sell_bps);
       add(box,'p','Indicative buy / sell with input fee '+f(pool.fee_on_input)+' · output fee '+f(pool.fee_on_output));
      }
      if(pool.eligible){
       add(box,'p','Modeled buy / sell '+both(pool.buy_bps,pool.sell_bps)+' · Published Soroswap pair match');
       add(box,'small','Pair WASM SHA-256 '+pool.wasm_hash);
      }else add(box,'small',r.routes?.aqua_checks?.[pool.id]?'Shown in Paths · four matching Aquarius probes':'Excluded · '+pool.reason.replaceAll('_',' '));
    }
    if(r.gaps?.length)add(e,'small',r.gaps.map(x=>x.replaceAll('_',' ')).join(' · '));
    if(!r.soroban.length)add(e,'p','No matched Soroban reserve snapshot in this comparison.');
    add(e,'small','This single-venue panel uses SDEX and eligible Soroswap pairs. Nine factory pairs are checked in new recordings. See Paths for independently checked Aquarius pools. Network fees excluded.');
  };
 }
 add(root,'div',null,'detail').id='venue-detail';
 const first=v.rows.findIndex(r=>r.review_deposit);
 root.querySelectorAll('button')[Math.max(first,0)].click();
}
function rows(){
 const root=$('rows');root.replaceChildren();
 const heads=['Market','Before','After','USDC allocated','Result'];
 tableRow(root,heads);
 const active=[...plan.rows].sort((a,b)=>Number(b.spent_usdc)-Number(a.spent_usdc));
 for(const r of active){
  const row=tableRow(root,heads,[label(market(r.pair_id)),percent(r.before_bps),percent(r.after_bps),money(r.spent_usdc),outcome[r.state]],true);
  row.lastChild.className=ok(r)?'pass':'miss';
  row.onclick=()=>{
   for(const b of root.querySelectorAll('button'))b.classList.toggle('selected',b===row);
   const x=market(r.pair_id),source=scan.frame.sources[r.pair_id],e=$('evidence');
   e.replaceChildren();add(e,'h3',label(x)+' · '+outcome[r.state]);
   const why={INTACT:'The pool already meets the limit. No additional liquidity is allocated.',
    RESTORED:'First pass at '+r.required_units+' of 90 slices, with '+r.buffer_units+' extra reserved. Modeled deposit '+money(r.base)+' '+asset(x.base)+' + '+money(r.quote)+' '+asset(x.quote)+'.',
    DEFERRED:'This pool needs '+r.required_units+' slices. Other markets or your demand rules took precedence.',
    UNMET:'Even the full simulated budget cannot bring this pool within the selected limit.'};
   add(e,'p',why[r.state]+' Equal allocation cost '+percent(r.equal_bps)+'.');
   add(e,'p','Nominal cost '+percent(r.nominal_bps)+' · '+(r.gain_bps_per_1000==null?'No deposit':money(r.gain_bps_per_1000)+' bps improvement per 1,000 USDC')+' · '+(r.shock_samples?r.shock_misses+' misses in '+r.shock_samples+' depth shocks · RMS '+pct(r.rms_depth_pct)+' · worst drop '+pct(r.tail_drop_pct):'No prior depth changes available'));
   add(e,'p',(r.volume_usdc==null?'Volume unavailable':money(r.volume_usdc)+' USDC observed in '+r.bars+' five-minute intervals')+' · Turnover '+pct(r.turnover_pct)+(config.objective==='demand'?' · Score '+Number(r.demand_weight).toFixed(4)+' · '+r.demand_status.replaceAll('_',' '):''));
   function link(text,url){const a=add(e,'a',text+' ↗');a.target='_blank';a.rel='noopener noreferrer';a.href=url;}
   link('Native pool · '+r.pool_id,'https://horizon.stellar.org/liquidity_pools/'+r.pool_id);
   for(const ledger of source.freshness.observed_ledgers)link('Ledger '+ledger+' · '+time(source.observed_ms),'https://horizon.stellar.org/ledgers/'+ledger);
   for(const a of [x.base,x.quote])if(a.issuer)link(asset(a)+' issuer · '+a.issuer,'https://stellar.expert/explorer/public/asset/'+a.code+'-'+a.issuer);
   for(const a of x.excluded)if(/^C[A-Z2-7]{55}$/.test(a.id))link(a.venue+' · excluded · '+a.id,'https://stellar.expert/explorer/public/contract/'+a.id);
   add(e,'small','External network references · explorer values can change. Capture SHA-256 '+source.capture_id);
  };
 }
 root.querySelector('button').click();
}
function shortAsset(id){
 if(id==='native')return 'XLM';
 const [code,issuer]=id.split(':');
 return asset({code,issuer});
}
function networkEvidence(root,v){
 const box=add(root,'section');box.id='network-evidence';
 add(box,'div','STELLAR  /  SOURCE CHECKS','kicker');
 add(box,'h3','Ledger and contract identity');
 const b=v.bell,g=v.registry;
 if(b){
  add(box,'p','Protocol '+b.protocol+' · ledger '+b.ledger+' · '+new Date(b.close_ms).toISOString()+' · '+b.precision.toLowerCase()+' precision');
  const a=add(box,'a','Inspect matching ledger header ↗');
  a.href='https://horizon.stellar.org/ledgers/'+b.ledger;a.target='_blank';a.rel='noopener noreferrer';
 }else add(box,'p','No matched ledger header for this recording.','hint');
 if(g){
  const d=add(box,'details',null,'route-card');
  add(d,'summary','Stellar Registry · '+g.rows.filter(r=>r.state==='MATCH').length+' / '+g.rows.length+' addresses matched');
  add(d,'p','Root '+g.root+' · ledger '+g.ledger);
  for(const r of g.rows){
   add(d,'strong',r.project+'/'+r.name+' · '+r.state,r.state==='MISMATCH'?'miss':'');
   if(r.manifest_revision){
    const ref=add(d,'a',' Soroswap manifest · source package '+r.manifest_package_version+' ↗');
    ref.href='https://github.com/soroswap/core/blob/'+r.manifest_revision+'/public/mainnet.contracts.json';ref.target='_blank';ref.rel='noopener noreferrer';
   }
   add(d,'p','Expected '+r.expected+' · resolved '+(r.resolved||'unavailable'));
   add(d,'p','Observed code at the expected address · '+(r.code||'unavailable'),'hint');
  }
  add(d,'small','Match checks the address and expected executable. The source package version is taken from the public repository. Independent rebuild and security audit are outside this check.');
 }else add(box,'p','No matched registry observation.','hint');
 const a=v.activity;
 add(box,'h3','Soroban pool activity');
 if(!a||a.state!=='COMPLETE'){
  add(box,'p',a?a.method+' · '+a.state+' · no activity count available.':'No activity sample for this recording.','hint');return;
 }
 if(a.method==='getEvents')add(box,'p','queryEvents unavailable · getEvents fallback covers the latest 360 sampled ledgers within this RPC’s retention window. Earlier history is excluded.','hint');
 add(box,'p',a.method+' · ledgers '+a.min+'–'+a.max+' · '+a.events+' contract events. These counts measure activity, not trade volume. Each window is independent.');
 const cols=['Contract','Swaps','Deposits','Withdrawals','Other'];
 tableRow(box,cols);
 for(const [id,c] of Object.entries(a.counts)){
  const name=v.curve?.pools?.find(p=>p.contract===id)?.coins.map(x=>x.symbol).join(' / ');
  const line=tableRow(box,cols,[(name||'Pool')+' · '+id.slice(0,6)+'…',String(c.swap),String(c.deposit),String(c.withdraw),String(c.other)]);
  line.title=id;
 }
}
function stablePanel(box,comparison){
 if(!comparison)return;
 const covered=comparison.directions.filter(r=>r.output!=null);
 add(box,'h3',covered.length+' / '+comparison.directions.length+' size and direction checks have quotes');
 const form=add(box,'div',null,'actions periods');
 const field=(title,options)=>{
  const l=add(form,'label',title);const el=add(l,'select');
  for(const [value,text] of options)el.add(new Option(text,value));
  el.value=String(options[0][0]);return el;
 };
 const size=field('Input size',[[1,'1 unit'],[100,'100 units']]);
 const shock=field('Output token depeg',comparison.shocks_pct.map(n=>[n,n+'%']));
 const list=add(box,'div');
 const draw=()=>{
  list.replaceChildren();
  const cols=['Direction','Best output','Pool','Loss · bps','Reverse'];
  tableRow(list,cols);
  for(const r of comparison.directions.filter(x=>x.input===Number(size.value))){
   const i=comparison.shocks_pct.indexOf(Number(shock.value));
   tableRow(list,cols,[r.from+' → '+r.to,r.output??'Unavailable',r.contract?r.contract.slice(0,6)+'…':'—',r.loss_bps?.[i]??'—',r.output==null?'—':r.two_sided?'Available':'Missing']);
  }
 };
 size.onchange=shock.onchange=draw;draw();
 add(box,'p','Each direction selects the largest matching output at this size. Loss assumes initial 1:1 parity within USD or EUR and discounts only the output value. Negative loss means a premium. Reverse checks use the same input size. No price oracle or guaranteed fill.','hint');
}
function curvePanel(root,v){
 const box=add(root,'section');box.id='curve';
 add(box,'div','CURVE  /  STABLESWAP','kicker');
 add(box,'h3','What can stablecoin pools quote?');
 if(!v?.pools?.length){
  add(box,'p',archived?'The fixed archive has no Curve observations.':'No matching Curve observation for this recording.');return;
 }
 add(box,'p',v.pools.length+' of '+v.tracked+' tracked pools returned verified balances. Each read uses 1 or 100 units of the source token. These markets sit outside the nine-pair allocation.');
 add(box,'p','Amounts come from unsigned get_dy simulations. Missing quotes may reflect an imbalanced pool or unavailable data. Each direction is sampled separately. No exchange or execution guarantee.','hint');
 stablePanel(box,v.comparison);
 for(const p of v.pools){
  const card=add(box,'details',null,'route-card');
  const pair=p.coins.map(c=>c.symbol).join(' / ');
  add(card,'summary',pair+' · '+p.contract.slice(0,6)+'…'+p.contract.slice(-5)+' · '+p.quotes.length+' quotes');
  const link=add(card,'a','Inspect contract ↗');link.href='https://stellar.expert/explorer/public/contract/'+p.contract;link.target='_blank';link.rel='noopener noreferrer';
  add(card,'p','Balance ledger '+p.balance_ledger+' · '+time(p.at)+' · '+p.coins.map(c=>c.reserve+' '+c.symbol).join(' + '));
  const w=v.comparison?.balances.find(x=>x.contract===p.contract);
  if(w)add(card,'p','Reserve mix at parity · '+w.weights.map(c=>c.coin+' '+Number(c.share_pct).toFixed(2)+'%').join(' / '),'hint');
  const heads=['Source','Input','Destination','Output','Ledger'];
  tableRow(card,heads);
  for(const a of p.coins)for(const b of p.coins)if(a!==b)for(const size of [1,100]){
   const q=p.quotes.find(x=>x.from===a.symbol&&x.to===b.symbol&&x.input===size);
   tableRow(card,heads,[a.symbol,size,b.symbol,q?.output??'Unavailable',q?.ledger??'—']);
  }
 }
}
const actionsByMarket={
 HOLD:'Pause for review',CHECK_SHORTFALL:'Recheck shortfall',PROTECT_FALLBACK:'Protect fallback',RESTORE:'Restore coverage',
 ALREADY_COVERED:'No deposit needed',SHARED_PATH:'Shared route',BEYOND_CAP:'Beyond direct cap',DEMAND_FILTER_OR_BUDGET:'Demand or budget',STRESS_OR_BUDGET:'Stress or budget',BUDGET_LIMIT:'Budget limit'
};
const guardText={CIRCLE_MISMATCH:'Circle asset mismatch',FACTORY_EXCLUDED:'Soroswap excluded',REGISTRY_INCOMPLETE:'Registry incomplete',WITHDRAWALS_EXCEED_DEPOSITS:'More withdrawals than deposits in sampled contracts',EVENTS_UNAVAILABLE:'Event window unavailable',ORACLE_DIVERGENCE:'Oracle disagreement',USDC_PEG_ALERT:'USDC peg gap above 1%',PRICE_CHECK_INCOMPLETE:'USD marks incomplete'};
const decisionReason={
 LOW_TURNOVER:'Too little observed demand for this deposit. Compare a smaller budget or Market impact.',
 EVIDENCE_REVIEW:'Check price agreement and interval coverage before considering funding.',
 MANDATE_REQUIRED:'Choose a priority basis to document why ordinary turnover rules may be waived.',
 RECHECK_DUE:'Review expired. Request a new recording before relying on this scenario.',
 RISK_HOLD:'A risk check blocked new deposits. Resolve the hold before reviewing again.',
 INCOMPLETE_CHECKS:'The current recording is a preview. Wait for matched books, prices and registry checks.',
 UNKNOWN_ACTIVITY:'Demand is unknown. Obtain a complete activity window first.',
 FUNDED_MISS:'A funded market still misses the limit. Review its two-way cost.',
 NO_NEW_DEPOSIT:'This policy found no additional deposit to propose.',
 LOW_GAIN:'Additional coverage is below one percentage point of observed activity. Compare Market impact or document a launch priority.',
 LAUNCH_PRIORITY:'The explicit issuer priority changes the funding decision. Check that the launch mandate still applies.',
 ACTIVITY_GAIN:'Modeled coverage gains at least one percentage point of observed activity. Verify the mandate and external liquidity.'
};
function committee(root,d){
 const verdict=add(root,'div',null,'verdict '+d.decision.toLowerCase());
 add(verdict,'strong',d.decision+' · simulation only');
 add(verdict,'p',decisionReason[d.reason]);
 if(d.mandate)add(verdict,'p','Launch priority · '+label(market(d.mandate))+' · '+(d.mandate_reason||'explore only').replaceAll('_',' '));
 if(d.incremental_activity_usdc!=null)add(verdict,'p',money(d.incremental_activity_usdc)+' of '+money(d.observed_activity_usdc)+' USDC in reported six-hour activity added. Independent quotes, no realized savings.');
 const rate=x=>x==null?'unknown':Number(x).toLocaleString('en-US',{maximumSignificantDigits:6});
 add(verdict,'p','Added share · '+rate(d.volume_gain_pp)+' pp in scope · '+rate(d.network_gain_pp)+' pp across nine markets · '+rate(d.increment_per_100_usdc)+' USDC activity per 100 USDC proposed.');
 for(const r of d.pairs.filter(r=>Number(r.amount_usdc)>0)){
  add(verdict,'p',label(market(r.pair_id))+' · '+(r.volume_usdc??'unknown')+' USDC · '+r.bars+' active / '+(r.no_record??'?')+' empty / '+(r.missing??'?')+' missing · '+(r.evidence_flags.join(', ').replaceAll('_',' ').toLowerCase()||'checks passed'),'hint');
 }
 const variants=scan.venue_review.alternatives;
 if(variants){
 const cols=['Same recording','Spend · USDC','Pass','Added share','Stress'];
 tableRow(root,cols);
 for(const x of variants)tableRow(root,cols,[titles[x.objective]||'No funding',money(x.spent_usdc),x.after+' / '+d.pairs.length,x.volume_gain_pp==null?'Unknown':Number(x.volume_gain_pp).toFixed(4)+' pp',x.stress_pass??'—']);
 const demand=variants.find(x=>x.objective==='demand');
 add(root,'p','Independent budgets · Market impact uses '+demand.floor_pct+'% minimum turnover. Stress removes external liquidity.','hint');
 }
 add(root,'p','Evidence '+d.input_id.slice(0,12)+' · '+time(d.valid_slot)+' · review by '+time(d.recheck_at_ms)+' · '+scan.build.slice(0,12),'hint');
}
function proposalPanel(){
 const root=$('route-summary'),p=scan.venue_review.paths.allocation,d=scan.proposal,s=p.screening;
 root.replaceChildren();
 root.hidden=archived;
 if(archived)return;
 if(expired(scan)){
   add(root,'h2','Historical review · confirmation pending');
   add(root,'p','The review deadline has passed. Refresh for the next matched recording.');
   return;
 }
 if(!scan.venue_review.ready){
   add(root,'h2','Preview · evidence pending');
   add(root,'p','Awaiting matched order books and venue context. Recheck after the next capture. No funding recommendation is available.');
   return;
 }
 const top=add(root,'div',null,'heading');
 add(top,'div','ROUTE PROPOSAL   /   '+titles[p.objective].toUpperCase(),'kicker');
 add(top,'span',d.status,'review-tag '+d.status.toLowerCase());
 committee(root,d);
 add(root,'h2',d.status==='HOLD'?'Hold new funding for review':p.after+' of '+d.pairs.length+' markets within target');
 add(root,'p',p.before+' already pass across available venues. The model allocates '+money(p.spent_usdc)+' USDC and keeps '+money(p.unused_usdc)+' USDC in reserve.');
 const grid=add(root,'div',null,'review-grid');
 for(const [title,value] of [['Added volume coverage',d.volume_gain_pp==null?'Unknown':Number(d.volume_gain_pp).toFixed(3)+' pp'],['Need external depth',d.external_dependencies.length+' pairs'],['Pass native stress',d.stress_fallback+' / '+d.pairs.length]]){
  const cell=add(grid,'div');add(cell,'span',title);add(cell,'strong',value);
 }
 if(d.volume_gain_pp==null)add(root,'p','Activity is incomplete. Review demand before allocating.','hint');
 else if(Number(d.volume_gain_pp)<1)add(root,'p','Less than one percentage point of additional volume coverage. Compare Market impact before committing capital.','hint');
 if(s.reasons.length)add(root,'p',s.reasons.map(k=>guardText[k]).join(' · '),'hint');
 if(s.spent_usd!=null)add(root,'p','Modeled spend at the observed Circle USDC mark of $'+Number(s.usdc_mark).toFixed(5)+' is $'+money(s.spent_usd)+'.','hint');
 const controls=add(root,'div',null,'actions');
 const button=add(controls,'button','Route proposal PDF ↓','primary');
 button.type='button';button.onclick=()=>exportScan('route');
 add(controls,'a','Review each market ↓').href='#capital-network';
 const detail=add(root,'details');add(detail,'summary','When to reconsider this proposal');
 add(detail,'p','Recheck at the next capture ('+time(d.recheck_at_ms)+'), on a material price change, or if a required venue loses depth. A hold sets new route funding to zero. The native plan stays visible as a separate comparison.','hint');
 add(detail,'p','Volume uses reported pair activity over six hours. Percentage points compare route funding with no funding. Native stress removes external venues and combines the recorded depth decline with ±20% price shocks.','hint');
 if(d.external_dependencies.length)add(detail,'p','Needs a second source or an indirect path · '+d.external_dependencies.map(k=>label(market(k))).join(', '),'hint');
}
function routeHistory(section){
 add(section,'h3','Does the plan hold up?');
 add(section,'a','Replay the verified 1h, 6h and 24h case ↗').href='/decision';
 if(archived){add(section,'p','The full rolling series requires hosted recordings.','hint');return}
 const bar=add(section,'div',null,'actions periods'),dailyBar=add(section,'div',null,'actions'),box=add(section,'div');
 add(box,'p','Compare the last 12 hourly checkpoints. Each plan is fixed at entry, then quoted again after the selected interval. Recorded endpoints only.','hint');
 let revision=0;
 for(const period of [1,6,24,'weekly']){
  const daily=period==='weekly',h=daily?24:period;
  const button=add(daily?dailyBar:bar,'button',daily?'7 daily checks · 03:00 UTC':'After '+h+'h');
  if(daily)button.id='weekly';
  button.type='button';
  button.onclick=async()=>{
   if(!scan||dirty||busy)return;
   replayRequest?.abort();
   const controller=replayRequest=new AbortController();
   const deadline=setTimeout(()=>controller.abort(),45000);
   const id=++revision,source=scan,at=source.frame.observed_ms;
   const current=()=>id===revision&&source===scan&&!dirty;
   box.replaceChildren();add(box,'p','Checking recorded order books and pools…');
   try{
    const result=await request('/api/performance',{...config,observed_ms:at,hours:daily?168:72,route_horizon:h},controller.signal);
    if(!current())return;
    const x=result.route_replay;
    if(result.frame.observed_ms!==at||x.horizon!==h||x.source!=='RECORDED_ONLY'||x.execution_authorized!==false)throw Error('Observation changed. Refresh the plan.');
    box.replaceChildren();
    add(box,'h4',h+'h later · '+x.eligible+' / '+(daily?7:12)+' matched windows');
    if(daily){
     const d=x.daily;
     add(box,'p',d.status.replaceAll('_',' ')+' · '+d.observed+' of 5 new days recorded since 22 Dec 2026 at 03:00 UTC · '+d.paired+' distinct equal-cost days. Earlier dates are retrospective.','hint');
     const cols=['Start · UTC','Outcome','Thin / flat','USDC · thin','USDC · flat'];
     tableRow(box,cols);
     for(const day of d.manifest){
      const date=new Date(day.start_ms).toISOString().slice(0,10);
      tableRow(box,cols,[date,day.status.replaceAll('_',' '),day.flat?day.cushion.passed+' / '+day.flat.passed:'—',day.flat?money(day.cushion.spent_usdc):'—',day.flat?money(day.flat.spent_usdc):'—']);
     }
     add(box,'p','Each interval ends at 03:00 UTC the following day. Missing or unverified endpoints are excluded. Identical deposits count as ties. No policy changes automatically.','hint');
    }
    if(!x.eligible)add(box,'p','Waiting for matching order books and pool snapshots at both endpoints. No historical score yet.');
    else{
     const cols=['Entry policy','Passed','Checks','Mean USDC','Coverage'];
     tableRow(box,cols);
     for(const [id,name] of [['route','Route plan'],['native','Native plan'],['equal','Equal split'],['buffered','Buffered native'],['unfunded','Unfunded'],['cushion','Thin margins'],['flat','Flat buffer']]){
      const row=x.methods[id];tableRow(box,cols,[name,row.passed,x.checks,money(row.mean_usdc),(100*row.passed/x.checks).toFixed(1)+'%']);
     }
     add(box,'p',x.retained+' of '+x.initial_passes+' initial passes still cleared the limit. '+x.same_best+' kept the same best paths. '+x.original_passes+' still passed on the exact original venues and splits.','hint');
     add(box,'p',x.non_overlapping+' non-overlapping windows. Each endpoint can reroute. Missing endpoints are skipped.','hint');
     const fair=x.matched_spend,last=x.windows[x.windows.length-1];
     add(box,'h4','Can spare capital protect a thin margin?');
     add(box,'p','Thin margins tests one extra slice per funded market under 2 bps of headroom. Flat buffer assigns the same number of slices in market order. Experimental only.','hint');
     add(box,'p',fair.windows?fair.cushion+' vs '+fair.flat+' passes over '+fair.windows+' distinct, spend-matched plans.':'No distinct spend-matched comparison. Identical deposits provide no evidence of an advantage.');
     add(box,'p','Latest matched exit · '+time(last.end_slot)+' · '+last.challenge.native_only_exit+' pass with native liquidity alone · risk '+last.challenge.exit_screen,'hint');
     for(const r of last.challenge.lost)add(box,'p',label(market(r.pair_id))+' · '+(r.over_bps==null?'No two-way quote':Number(r.over_bps).toFixed(3)+' bps above limit'),'hint');
    }
    const save=add(box,'button','Download route replay ↓');save.type='button';
    save.onclick=()=>{if(current())download(JSON.stringify(result,null,2),'application/json',daily?'depthatlas-daily.json':'depthatlas-routes-'+h+'h.json')};
   }catch(e){if(current()){box.replaceChildren();add(box,'p',controller.signal.aborted?'Replay timed out. Try the fixed case or retry.':e.message)}}finally{clearTimeout(deadline);if(replayRequest===controller)replayRequest=null}
  };
 }
}
function routeFunding(root,p){
 if(!p)return;
 const section=add(root,'section');section.id='capital-network';
 add(section,'div','MULTI-VENUE  /  CAPITAL','kicker');
 if(!archived&&!scan.venue_review.ready){
  add(section,'p','Preview only. Waiting for complete venue evidence.');
  routeHistory(section);return;
 }
 add(section,'h3',p.after+' of '+p.rows.length+' markets clear both directions');
 add(section,'p','Using '+money(p.spent_usdc)+' USDC leaves '+money(p.unused_usdc)+' USDC in reserve. '+p.before+' markets passed before funding. The selected native plan allocates '+money(p.original_usdc)+' USDC.');
 add(section,'p',titles[p.objective]+' · '+({capital:'Fund the least expensive recoveries first.',coverage:'Add spare slices to improve tight direct margins where feasible.',demand:'Favor observed turnover and active intervals, respecting priority and the turnover floor.',robust:'Require a stressed native fallback for new deposits.'})[p.objective]+' Independent trades use the same available external depth.','hint');
 const cols=['Market','Native plan','Route plan','Buy · bps','Sell · bps'];
 tableRow(section,cols);
 const fmt=s=>s?s.cost_bps+(s.passes?' ✓':' ×'):'Unavailable';
 for(const r of p.rows)tableRow(section,cols,[label(market(r.pair_id)),money(r.original_usdc),money(r.allocated_usdc),fmt(r.buy),fmt(r.sell)]);
 const reason=add(section,'details',null,'route-card');add(reason,'summary','Why fund or skip each market?');
 const fields=['Market','Decision','6h activity · USDC','Direct fallback','Stressed'];
 tableRow(reason,fields);
 for(const r of scan.proposal.pairs)tableRow(reason,fields,[label(market(r.pair_id)),actionsByMarket[r.action],r.volume_usdc==null?'Unknown':money(r.volume_usdc),!r.passes?'Unresolved':r.external_dependency?'Needs route':'Pass',r.stressed?'Pass':'Miss']);
 for(const r of scan.proposal.pairs.filter(x=>Number(x.amount_usdc)>0&&x.headroom_bps!=null))add(reason,'p',label(market(r.pair_id))+' · '+Number(r.headroom_bps).toFixed(3)+' bps of headroom','hint');
 const bridges=Object.entries(p.bridge_uses).map(([id,n])=>shortAsset(id)+' × '+n);
 if(bridges.length)add(section,'p','Intermediate assets across buy and sell paths · '+bridges.join(' · '),'hint');
 const details=add(section,'details',null,'route-card');add(details,'summary','Inspect post-funding paths');
 for(const r of p.rows)for(const k of ['buy','sell'])add(details,'p',label(market(r.pair_id))+' · '+k+' · '+(r[k]?.legs.map(l=>shortAsset(l.from)+' → '+shortAsset(l.to)+' via '+l.venue).join(' / ')||'No path'));
 routeHistory(section);
}
function intelligence(){
 const root=$('paths'),v=scan.venue_review,p=v.paths,risk=v.risk;
 root.replaceChildren();
 add(root,'div','ROUTING  /  BEFORE FUNDING','kicker');
 add(root,'h3','Which deposits deserve another look?');
 add(root,'p',p.buy_pass+' of '+v.rows.length+' buys and '+p.sell_pass+' sells clear the limit. Review '+money(p.review_usdc)+' USDC where paths clear both sides and the direct native pool falls short.');
 add(root,'p','Up to three hops, two sources per hop in 10% increments. Every native pool loses '+config.exit_pct+'%. Other sources stay fixed. Each direction is independent. This estimate does not reduce your allocation.','hint');
 const heads=['Market','Direct sources','Buy cost','Sell cost','Review · USDC'];
 tableRow(root,heads);
 for(const row of v.rows){
  const r=row.routes,m=market(row.pair_id);
  const cost=d=>d?percent(d.cost_bps)+(d.passes?' ✓':''):'Unavailable';
  const line=tableRow(root,heads,[label(m),[...new Set(r.sources)].map(s=>r.sources.filter(t=>t===s).length>1?s+' ×'+r.sources.filter(t=>t===s).length:s).join(' · '),cost(r.buy),cost(r.sell),money(r.review_usdc)],true);
  line.onclick=()=>{
   for(const b of root.querySelectorAll('button'))b.classList.toggle('selected',b===line);
   const box=$('route-card');box.replaceChildren();
   add(box,'strong',label(m)+' · '+money(config.trade_usdc)+' USDC per direction');
   if(r.axis)add(box,'p','AXIS · ledger '+r.axis.ledger+' · '+time(r.axis.at)+' · aggregated book, before settlement costs','hint');
   for(const [pool,c] of Object.entries(r.aqua_checks||{}))add(box,'p','Aquarius · '+pool+' · '+c.samples.length+' matching swap probes · ledger '+c.ledger,'hint');
   for(const k of ['buy','sell']){
    const side=k==='buy'?'Buy':'Sell',h=r.horizon?.[k];
    add(box,'p',side+' · '+(r[k]?.legs.map(l=>l.in+' '+shortAsset(l.from)+' → '+l.out+' '+shortAsset(l.to)+' via '+l.venue.replace(/C[A-Z2-7]{55}/g,id=>id.slice(0,6)+'…'+id.slice(-5))).join('   /   ')||'No complete path'));
    if(h){
     const via=h.via.length?' via '+h.via.map(shortAsset).join(' → '):' direct';
     const link=add(box,'a','Horizon · 100 '+asset(k==='buy'?m.quote:m.base)+' → '+h.output+' '+asset(k==='buy'?m.base:m.quote)+via+' · ledger '+h.ledger+' ↗');
     link.href=h.url;link.rel='noopener noreferrer';link.target='_blank';
    }else add(box,'small','No matched Horizon reference.');
   }
   add(box,'p','Horizon strict-send uses 100 source units at observation time, before stress. Opening the link fetches a new public quote.','hint');
  };
 }
 add(root,'div',null,'route-card').id='route-card';
 root.querySelector('button')?.click();
 routeFunding(root,p.allocation);
 curvePanel(root,v.curve);
 networkEvidence(root,v);
 add(root,'div','ASSET RISK  /  USD','kicker');
 add(root,'h3','Can the pool price be cross-checked?');
 add(root,'p',risk.assets.filter(a=>a.state==='AGREED').length+' / '+risk.assets.length+' assets have two accepted USD prices. '+(risk.as_of_ms?'Checked '+time(risk.as_of_ms)+'.':'Archive has no paired oracle observations.'));
 for(const [id,g] of Object.entries(risk.market_deviations)){
  add(root,'p',label(market(id))+' · pool vs feed gap '+g.gap_bps+' bps'+([g.base_source,g.quote_source].includes('SINGLE_DEX_FEED')?' · single DEX feed involved':' · dual USD feeds')+(g.alert?' · Review price':''),g.alert?'miss':'pass');
 }
 add(root,'p','We require Reflector within 15 minutes and RedStone within 60 minutes, with prices within 1% of their mean. Reflector DEX is a single USDC reference. An SDEX midpoint uses the best bid and ask, with a separate price anchor. Neither counts as two independent USD oracles. Spreads above 5% are flagged. Issuer permissions indicate capabilities, not actions.','hint');
 const grid=add(root,'div',null,'asset-grid');
 for(const a of risk.assets){
  const c=add(grid,'details'),f=a.issuer_controls?.flags;
  const title=shortAsset(a.asset)+' · '+(a.price_usd?'$'+Number(a.price_usd).toPrecision(6):a.state==='DIVERGENT'?'Price disagreement':a.reference_usd?'DEX feed · $'+Number(a.reference_usd).toPrecision(5):a.book_reference?'Book only':'No reference');
  add(c,'summary',title+(a.depeg_alert?' · Review peg':''));
  add(c,'p',a.asset,'hint');
  if(a.peg_gap_bps!=null)add(c,'p','USD peg gap '+a.peg_gap_bps+' bps'+(a.depeg_alert?' · Review peg':''),a.depeg_alert?'miss':'pass');
  if(a.spread_bps!=null)add(c,'small','Oracle spread '+a.spread_bps+' bps');
  if(a.book_reference){
   const b=a.book_reference;
   add(c,'p','SDEX midpoint ≈ $'+Number(b.usd).toPrecision(6)+' via '+shortAsset(b.via)+' · '+b.spread_bps+' bps spread · ledger '+b.ledger+(b.wide?' · Wide spread':''),b.wide?'miss':'hint');
  }
  for(const d of a.feeds)add(c,'p',d.provider+' · '+d.price+' '+(d.unit||'USD')+' · '+time(d.published_ms)+' · '+(d.accepted?'accepted':'excluded')+' · ledger '+d.ledger);
  if(f){
   for(const [k,name] of [['auth_required','Approval required'],['auth_revocable','Revocable'],['auth_clawback_enabled','Clawback enabled'],['auth_immutable','Immutable']])
    add(c,'div',name+' · '+(f[k]===true?'Yes':f[k]===false?'No':'Unknown'));
   const link=add(c,'a','Inspect issuer ↗');link.href=a.issuer_controls.url;link.target='_blank';link.rel='noopener noreferrer';
  }else add(c,'p',a.asset==='native'?'Native asset · no issuer':'Issuer controls unavailable');
 }
}
let launchSeq=0,canRecover=false;
function resetLaunch(){
 launchSeq++;$('l-output').replaceChildren();$('l-note').textContent='';
 $('l-run').disabled=!scan||dirty;
 $('bridge-policy').hidden=$('recovery').hidden=$('recovery-note').hidden=archived||!canRecover;
 $('l-hours').disabled=archived;
 $('l-hours').parentElement.hidden=archived;
}
function showLaunch(x){
 const root=$('l-output'),p=x.params;
 root.replaceChildren();
 add(root,'h3',x.recommended?'Lowest required capital · '+x.recommended:'No design clears both sides within budget');
 add(root,'p',p.code+' · '+money(p.trade_usdc)+' USDC trade · '+p.target_bps+' bps limit · '+p.withdrawal_pct+'% removed · '+p.depeg_pct+'% price loss. '+(p.dataset==='bundle'?'Fixed archive':'Recorded Mainnet')+' · '+time(x.source_ms));
 const heads=['Pool design','Min. capital¹','After price loss¹','Buy / sell · bps','Max trade¹'];
 tableRow(root,heads);
 const amount=n=>n==null?'Out of range':money(n);
 for(const r of x.rows){
  const el=tableRow(root,heads,[r.design,amount(r.needed_usdc),amount(r.stress_needed_usdc),r.buy_bps+' / '+r.sell_bps,amount(r.max_trade_usdc)]);
  el.firstChild.className=r.ready?'pass':'miss';
  const c=add(root,'details'),short=r.shortfall_usdc;
  add(c,'summary',(r.ready?'Pass':short==null?'Outside supply or model limits':'Short by '+amount(short)+' USDC')+' · Inspect reserves and shocks');
  add(c,'p',r.issue_tokens+' '+p.code+' + '+r.counter_units+' '+r.counter+' · '+amount(r.capital_usdc)+' USDC total · '+amount(r.idle_usdc)+' idle');
  if(r.passed_samples!=null)add(c,'p','XLM bridge passed '+r.passed_samples+' / '+x.samples+' hourly snapshots ('+x.reconstructed_samples+' reconstructed, '+x.requested_samples+' requested). Each sample resets the hypothetical pool.');
  for(const s of r.stress)add(c,'div',s.depeg_pct+'% price loss · '+s.buy_bps+' / '+s.sell_bps+' bps · '+(s.pass?'Pass':'Fail'),s.pass?'pass':'miss');
 }
 add(root,'p','¹ USDC. Both minima include the withdrawal. Costs and maximum trade use your price loss and available capital. Whole-USDC search up to 1B in capital and 10M per trade. Green marks a two-way pass at the latest snapshot.','hint');
 const actions=add(root,'div',null,'actions');
 add(actions,'button','Launch PDF ↓','desk').onclick=()=>download(launchBrief(x),'application/pdf','depthatlas-launch.pdf');
 add(actions,'button','Launch JSON ↓').onclick=()=>download(JSON.stringify(x,null,2),'application/json','depthatlas-launch.json');
}
$('launch-form').oninput=resetLaunch;
$('launch-form').onsubmit=async e=>{
 e.preventDefault();
 if(!scan||dirty||busy)return;
 resetLaunch();
 const seq=launchSeq,val=k=>$('l-'+k).value;
 if(val('code').toUpperCase()==='XLM'){$('l-note').textContent='Choose an issued asset code other than XLM.';return;}
 const p={model:'issuer-v1',dataset:config.dataset,hours:archived?12:Number(val('hours')),code:val('code'),supply:val('supply'),price_usdc:val('price'),budget_usdc:Number(val('budget')),trade_usdc:val('trade'),target_bps:val('target'),withdrawal_pct:val('exit'),depeg_pct:Number(val('shock'))};
 if(!archived&&canRecover&&val('recovery')==='include')p.include_recovery=true;
 $('l-run').disabled=true;$('l-note').textContent='Testing both directions…';
 try{
  const x=await request('/api/scanner',p);
  if(seq!==launchSeq)return;
  if(x.kind!=='ISSUER_LAUNCH'||!x.hypothetical||x.params.dataset!==p.dataset||x.source_ms!==scan.frame.observed_ms)throw Error('Snapshot changed. Refresh the page and rerun.');
  $('l-note').textContent='';showLaunch(x);
 }catch(err){if(seq===launchSeq)$('l-note').textContent=err.message;}
 finally{if(seq===launchSeq)$('l-run').disabled=false;}
};
function render(){
 const count=plan.rows.length;
 $('identity').textContent=focus?'Issuer workspace · '+asset(focus.asset)+' · '+focus.id:'All native markets · Shared budget';
 $('all').hidden=!focus;
 $('result').hidden=false;$('stats').replaceChildren();
 for(const [k,v] of [['Native markets',count],['Within limit',plan.covered+' / '+count],['Allocated · USDC',money(plan.spent_usdc)],['Unused · USDC',money(plan.remaining_usdc)]]){
  const el=add($('stats'),'div',k);add(el,'strong',v);
 }
 $('takeaway').textContent=plan.covered+' / '+count+' within your cost limit';
 $('reason').textContent='After a '+plan.exit_pct+'% withdrawal, the plan brings '+(plan.covered-plan.before)+' more markets within the '+percent(config.target_bps)+' cost limit. '+money(plan.remaining_usdc)+' USDC remains unallocated.';
 if(config.objective==='demand'&&!plan.units&&plan.covered<plan.rows.length){
  $('reason').textContent+=' No additional market qualifies under these settings. Inspect each market’s turnover and required budget or select a priority.';
 }
 $('meters').replaceChildren();
 for(const [k,v] of [['Unfunded',plan.before],['Equal split',plan.equal],['DepthAtlas',plan.covered]]){
  const line=add($('meters'),'div');add(line,'span',k);
  const m=add(line,'meter');m.max=count;m.value=v;m.setAttribute('aria-label',k);
  add(line,'strong',v+'/'+count);
 }
 $('asof').textContent=(archived?'Archive':'Recorded')+' · '+time(scan.frame.observed_ms);
 map();insights();rows();venueReview();treasury();intelligence();proposalPanel();resetLaunch();
}
function clearResults(){
 replayRequest?.abort();replayRequest=null;
 scan=plan=report=focus=null;resetLaunch();
 for(const id of ['map','stats','metrics','rows','evidence'])$(id).replaceChildren();
 $('result').hidden=$('export').hidden=true;$('asof').textContent='';
 $('focus').textContent='Select an asset to inspect its exposure.';
 $('test').disabled=true;
}
function lock(on){
 busy=on;for(const el of [...$('controls').elements,$('refresh'),$('fallback'),$('period'),$('recovery')])el.disabled=on;
 $('all').disabled=$('save-plan').disabled=on;settings();
 $('test').disabled=on||!scan||dirty;
}
async function run(auto=false,first=false){
 if(busy||!$('controls').reportValidity())return;
 clearResults();lock(true);dirty=false;
 $('message').textContent='Recalculating selected markets…';$('state').className='';
 try{
  if(!archived){
   const status=await request('/api/status');hosted=status.hosted_history;canRecover=status.historical_recovery===true;
   if(!hosted)archived=true;
  }
  config={dataset:archived?'bundle':'history',budget_usdc:$('budget').value,trade_usdc:$('trade').value,
    target_bps:String(Math.round(100*Number($('limit').value))),objective:$('objective').value,include_aquarius:false};
  Object.assign(config,{allocator:'v2',exit_pct:Number($('exit').value),asset_id:$('issuer').value,priority_pair:config.objective!=='demand'?'':$('priority').value});
  if(config.priority_pair&&$('mandate').value)config.mandate_reason=$('mandate').value;
  if(config.objective==='demand')config.min_turnover_pct=$('turnover').value;
  const data=await request('/api/scanner',config);
  if(data.rows.length!==9||data.coverage.mode!==(archived?'ARCHIVED':'RECORDED'))throw Error('Snapshot mismatch.');
  scan=data;plan=scan.plan;graph=scan.liquidity_map;markets=scan.rows;
  focus=graph.nodes.find(n=>n.id===config.asset_id);
  if(!plan||plan.rows.length!==(focus?focus.pairs.length:9)||scan.params.asset_id!==config.asset_id)throw Error('Scope mismatch.');
  $('issuer').replaceChildren(new Option('All markets','all'));
  for(const n of graph.nodes)$('issuer').add(new Option(asset(n.asset)+' · '+n.pairs.length+(n.pairs.length>1?' markets':' market'),n.id));
  $('issuer').value=config.asset_id;
  const here=new URL(location.href);
  if(focus)here.hash='issuer='+encodeURIComponent(focus.id);
  else if(here.hash.startsWith('#issuer='))here.hash='';
  history.replaceState(null,'',here);
  render();remember(scan);lastAttempt=Date.now();
  if(['#treasury','#paths','#launch','#curve','#network-evidence','#capital-network'].includes(location.hash)&&!auto)$(location.hash.slice(1)).scrollIntoView();
  $('state').textContent=(archived?'Archived example':'Stellar Mainnet · recorded')+' · '+time(scan.frame.observed_ms);
  $('state').className=archived?'':'ok';$('message').textContent='';
  $('fallback').hidden=archived;$('period').hidden=archived;
  $('refresh').textContent=archived&&hosted?'Retry Mainnet':'Refresh';
 }catch(e){
  if(first&&!archived&&!scan&&e.message.includes("observation is unavailable")){
   archived=true;lock(false);
   await run(auto);
   if(scan)$('message').textContent='Live observation unavailable. Showing a fixed 12-hour archive. Retry Mainnet for new data.';
   return;
  }
  clearResults();$('state').textContent='Analysis paused · '+e.message;$('message').textContent=e.message;
  $('fallback').hidden=archived;
 }finally{lock(false);}
 if(scan&&auto)await compare();
}
async function compare(){
 if(busy||!scan||dirty)return;
 lock(true);report=null;$('export').hidden=true;
 const m=$('metrics');m.replaceChildren();m.textContent='Checking hourly ledgers and replaying allocations…';
 try{
  const recover=!archived&&canRecover&&$('recovery').value==='include';
  const d=await request('/api/performance',{...config,...(recover?{include_recovery:true}:{}),observed_ms:scan.frame.observed_ms,exit_pct:plan.exit_pct,hours:archived?12:Number($('period').value)});
  if(d.frame.observed_ms!==scan.frame.observed_ms||d.scope!=='NATIVE_ONLY'||d.params.asset_id!==config.asset_id||d.pairs.join()!==scan.pairs.join())throw Error('Refresh to align snapshots.');
  const n=d.windows.length;m.replaceChildren();
  const desired=archived?12:Number($('period').value);
  if(recover&&!d.recovery)throw Error('Recovered history unavailable.');
  add(m,'h3',(archived?'Archived example':recover?'Retrospective Mainnet':'Recorded Mainnet')+' · '+n+' of '+desired+' hourly comparisons');
  add(m,'p',(focus?asset(focus.asset):'All markets')+' · '+d.pairs.length+' markets · Budget '+money(config.budget_usdc)+' USDC · Trade '+money(config.trade_usdc)+' USDC · '+percent(config.target_bps)+' limit · '+plan.exit_pct+'% exit · '+config.objective);
  if(d.recovery)add(m,'p',d.recovery.reconstructed_hours+' comparisons use at least one reconstructed endpoint. Evidence retrieved '+time(d.recovery.retrieved_ms)+'. Volume-weighted comparisons skip reconstructed decisions.','hint');
  if(n<desired)add(m,'p','Incomplete history. '+(desired-n)+' intervals lack eligible endpoints. Counts below cover available hours only.','miss');
  if(!n&&!archived&&desired<168){
   const h=desired===24?72:168;
   add(m,'button','Check '+h+' hours instead →').onclick=()=>{$('period').value=String(h);compare();};
  }
  if(n){
   add(m,'p',time(d.windows[0].entry)+' to '+time(d.windows[n-1].exit)+' · '+n*d.pairs.length+' market tests.');
   impact(m,d.summary[0].impact,true);
   const heads=['Allocation','Pass rate','Atlas matched','Hours','Atlas W / T / L','Volume · h','Avg spend','Off target'];
   tableRow(m,heads);
   const names={depthatlas:'DepthAtlas',equal:'Equal split',tvl:'Pool value',volume:'Volume',nearest:'Nearest three',buffered:'Buffered',unfunded:'No funding'};
   d.summary.forEach((r,i)=>tableRow(m,heads,[names[r.method],...(!r.windows?['No data','—','0','—','—','—','—']:[pct(r.pass_pct),pct(r.matched_pct),r.windows,i?[r.wins,r.ties,r.losses].join(' / '):'—',pct(r.volume_coverage_pct)+' · '+r.volume_hours,money(r.mean_spend_usdc),money(r.mean_off_target_usdc)])]));
   add(m,'p','Atlas matched uses the same hours as each baseline. W / T / L counts wins, ties and losses by passing markets. Volume shows coverage and complete hours. Spend and off-target capital are averages in USDC.');
  }
  add(m,'small','Report · '+d.report_id);report=d;$('export').hidden=false;
 }catch(e){m.textContent=e.message+' Refresh the scenario before retrying.';}finally{lock(false);}
}
function download(body,type,name){
 const a=document.createElement('a');a.href=URL.createObjectURL(new Blob([body],{type}));a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(a.href),30000);
}
$('export').onclick=()=>{if(report)download(JSON.stringify(report,null,2),'application/json','depthatlas-performance.json');};
$('all').onclick=()=>changeScope('all');
$('plan-json').onclick=()=>exportScan('json');
$('test').onclick=compare;
$('refresh').onclick=()=>{archived=false;run(review);};
$('fallback').onclick=()=>{archived=true;run(review);};
$('recovery').onchange=()=>{if(scan)compare();};
$('period').onchange=()=>{if(scan)compare();};
$('controls').oninput=e=>{dirty=true;if(e.target.id==='priority')$('mandate').value='';if(e.target.id==='issuer')$('priority').value='';settings();clearResults();$('message').textContent='Run the scenario to apply your changes.';};
$('controls').onsubmit=e=>{e.preventDefault();run(review);};
$('intro').hidden=review;document.body.classList.toggle('review',review);
for(const opt of $('exit').options){opt.value=opt.text;opt.text+='%';}
// Page navigation may change only the fragment, leaving the previous replay in memory.
window.addEventListener('hashchange',e=>{
 const id=url=>new URLSearchParams(new URL(url).hash.slice(1)).get('issuer');
 if(id(e.newURL)&&id(e.oldURL)!==id(e.newURL))location.reload();
 else if(focus&&id(e.oldURL)&&!id(e.newURL))history.replaceState(null,'','#issuer='+encodeURIComponent(focus.id));
});
const linked=new URLSearchParams(location.hash.slice(1)).get('issuer');
if(linked&&/^(native|[a-zA-Z0-9]{1,12}:G[A-Z2-7]{55})$/.test(linked))$('issuer').add(new Option('Linked issuer',linked,true,true));
settings();
if(location.hash==='#decisions')location.replace('/workspace#decisions');
else run(review,true);
function expired(s,now=Date.now()){
 return s.proposal.lifecycle?.state==='EXPIRED'||now>=s.proposal.recheck_at_ms;
}
function current(s){
 return s.proposal.lifecycle?.current===true&&!expired(s)&&s.venue_review.ready;
}
function remember(s){
 if(s.coverage.mode!=='RECORDED'||!s.venue_review.ready)return;
 previousScan=s;
 $('history-export').hidden=false;
 $('history-label').textContent='Historical copy · '+time(s.frame.observed_ms)+' · '+s.report_id.slice(0,10);
}
function historical(s,kind){
 if(!s)return;
 const stamp='depthatlas-historical-'+s.frame.observed_ms;
 if(kind==='json')download(JSON.stringify({historical:true,exported_ms:Date.now(),report:s},null,2),'application/json',stamp+'.json');
 else download(kind==='route'?routeBrief(s,true):allocationBrief(s,s.plan,kind==='treasury',true),'application/pdf',stamp+'-'+kind+'.pdf');
}
$('dated-json').onclick=()=>historical(previousScan,'json');
$('dated-pdf').onclick=()=>historical(previousScan,'route');
function sameReview(a,b){
 return a.report_id&&a.frame.observed_ms===b.frame.observed_ms&&a.proposal.input_id===b.proposal.input_id&&a.proposal.decision===b.proposal.decision&&a.proposal.reason===b.proposal.reason&&JSON.stringify(a.params)===JSON.stringify(b.params);
}
async function exportScan(kind){
 if(!scan||dirty||busy)return;
 if(archived)return historical(scan,kind);
 const source=scan;
 await run(false);
 if(!scan||archived||dirty||!current(scan)||!sameReview(source,scan)){
  $('message').textContent='Export paused. Check the refreshed evidence or use a dated historical copy.';return;
 }
 if(kind==='json')download(JSON.stringify(scan,null,2),'application/json','depthatlas-allocation.json');
 else download(kind==='route'?routeBrief(scan):allocationBrief(scan,plan,kind==='treasury'),'application/pdf','depthatlas-'+kind+'.pdf');
}
// A pending book can arrive late. Poll without tearing down independent historical views.
async function checkPending(source){
 if(polling||replayRequest||$('l-run').disabled)return;
 polling=true;lastAttempt=Date.now();
 try{
  const next=await request('/api/scanner',config);
  if(source!==scan||busy||dirty||archived||replayRequest||$('l-run').disabled)return;
  if(next.frame.observed_ms!==source.frame.observed_ms||next.proposal.input_id!==source.proposal.input_id||next.venue_review.ready!==source.venue_review.ready||expired(next)){
   await run(review);
  }
 }catch{
  if(source===scan)$('message').textContent='Confirmation unavailable. Historical results remain available.';
 }finally{polling=false}
}
function checkClock(foreground=false){
 if(archived||dirty||document.visibilityState!=='visible')return;
 const due=scan&&expired(scan);
 if(due){proposalPanel();$('state').textContent='Review expired · waiting for next recording';$('state').className='';}
 if(busy)return;
 if(!foreground&&scan&&!due&&!scan.venue_review.ready){
   if(Date.now()-lastAttempt>=30000)return checkPending(scan);
   return;
 }
 if(foreground||((due||!scan)&&Date.now()-lastAttempt>=30000)){
   lastAttempt=Date.now();return run(review);
 }
}
document.addEventListener?.('visibilitychange',()=>checkClock(true));
window.addEventListener('pageshow',e=>{if(e.persisted)checkClock(true)});
setInterval(()=>checkClock(),1000);
