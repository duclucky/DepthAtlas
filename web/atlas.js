'use strict';
const $=id=>document.getElementById(id);
const review=location.pathname==='/performance';
const money=x=>Number(x).toLocaleString('en-US',{maximumFractionDigits:2});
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
async function request(url,data){
 const res=await fetch(url,data?{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)}:{});
 if(!res.ok)throw Error(res.status===409||res.status===429?'Analysis is busy. Retry in a moment.':'This observation is unavailable. Refresh or open the archived demo.');
 const obj=await res.json();
 if(obj.execution_authorized!==false||obj.network!=='MAINNET')throw Error('Unexpected dataset.');
 return obj;
}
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
 demand:'Prioritize observed trading activity. An affordable priority overrides the turnover floor and missing volume.'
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
}
function changeScope(id){
 if(busy)return;
 $('priority').value='';$('issuer').value=id;settings();run(review);
}
function insights(){
 const e=$('insight');e.replaceChildren();
 const stats=add(e,'div',null,'stats');
 for(const [k,v] of [['Budget used',pct(plan.utilization_pct)],['USDC / recovery',plan.cost_per_recovery?money(plan.cost_per_recovery):'—'],['Volume covered',pct(plan.volume_coverage_pct)],['Exposed · USDC',plan.shock_exposed_usdc==null?'—':money(plan.shock_exposed_usdc)]]){
  add(add(stats,'div',k),'strong',v);
 }
 add(e,'p','Volume observed in '+plan.markets_observed+' of '+plan.rows.length+' markets over up to six hours. Exposure counts funded capital missing the limit under at least one observed hourly depth change. No probability forecast.','hint');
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
 map();insights();rows();
}
function clearResults(){
 scan=plan=report=focus=null;
 for(const id of ['map','stats','metrics','rows','evidence'])$(id).replaceChildren();
 $('result').hidden=$('export').hidden=true;$('asof').textContent='';
 $('focus').textContent='Select an asset to inspect its exposure.';
 $('test').disabled=true;
}
function lock(on){
 busy=on;for(const el of [...$('controls').elements,$('refresh'),$('fallback'),$('period')])el.disabled=on;
 $('all').disabled=on;settings();
 $('test').disabled=on||!scan||dirty;
}
async function run(auto=false){
 if(busy||!$('controls').reportValidity())return;
 clearResults();lock(true);dirty=false;
 $('message').textContent='Recalculating selected markets…';$('state').className='';
 try{
  if(!archived){
   const status=await request('/api/status');hosted=status.hosted_history;
   if(!hosted)archived=true;
  }
  config={dataset:archived?'bundle':'history',budget_usdc:$('budget').value,trade_usdc:$('trade').value,
    target_bps:String(Math.round(100*Number($('limit').value))),objective:$('objective').value,include_aquarius:false};
  Object.assign(config,{allocator:'v2',exit_pct:Number($('exit').value),asset_id:$('issuer').value,priority_pair:config.objective!=='demand'?'':$('priority').value});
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
  render();
  $('state').textContent=(archived?'Archived example':'Stellar Mainnet · recorded')+' · '+time(scan.frame.observed_ms);
  $('state').className=archived?'':'ok';$('message').textContent='';
  $('fallback').hidden=archived;$('period').hidden=archived;
  $('refresh').textContent=archived&&hosted?'Retry Mainnet':'Refresh';
 }catch(e){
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
  const d=await request('/api/performance',{...config,observed_ms:scan.frame.observed_ms,exit_pct:plan.exit_pct,hours:archived?12:Number($('period').value)});
  if(d.frame.observed_ms!==scan.frame.observed_ms||d.scope!=='NATIVE_ONLY'||d.params.asset_id!==config.asset_id||d.pairs.join()!==scan.pairs.join())throw Error('Refresh to align snapshots.');
  const n=d.windows.length;m.replaceChildren();
  const desired=archived?12:Number($('period').value);
  add(m,'h3',(archived?'Archived example':'Recorded Mainnet')+' · '+n+' of '+desired+' hourly comparisons');
  add(m,'p',(focus?asset(focus.asset):'All markets')+' · '+d.pairs.length+' markets · Budget '+money(config.budget_usdc)+' USDC · Trade '+money(config.trade_usdc)+' USDC · '+percent(config.target_bps)+' limit · '+plan.exit_pct+'% exit · '+config.objective);
  if(n<desired)add(m,'p','Incomplete history. '+(desired-n)+' intervals lack eligible endpoints. Counts below cover available hours only.','miss');
  if(n){
   add(m,'p',time(d.windows[0].entry)+' to '+time(d.windows[n-1].exit)+' · '+n*d.pairs.length+' market tests.');
   const heads=['Allocation','Pass rate','Atlas matched','Hours','Atlas W / T / L','Volume · h','Avg spend','Off target'];
   tableRow(m,heads);
   const names={depthatlas:'DepthAtlas',equal:'Equal split',tvl:'Pool value',volume:'Volume',nearest:'Nearest three',buffered:'Buffered'};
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
$('plan-json').onclick=()=>{if(scan&&!dirty)download(JSON.stringify(scan,null,2),'application/json','depthatlas-allocation.json');};
$('test').onclick=compare;
$('refresh').onclick=()=>{archived=false;run(review);};
$('fallback').onclick=()=>{archived=true;run(review);};
$('period').onchange=()=>{if(scan)compare();};
$('controls').oninput=e=>{dirty=true;if(e.target.id==='issuer')$('priority').value='';settings();clearResults();$('message').textContent='Run the scenario to apply your changes.';};
$('controls').onsubmit=e=>{e.preventDefault();run(review);};
$('intro').hidden=review;document.body.classList.toggle('review',review);
for(const opt of $('exit').options){opt.value=opt.text;opt.text+='%';}
// Page navigation may change only the fragment, leaving the previous replay in memory.
window.addEventListener('hashchange',e=>{
 const id=url=>new URLSearchParams(new URL(url).hash.slice(1)).get('issuer');
 if(id(e.oldURL)!==id(e.newURL))location.reload();
});
const linked=new URLSearchParams(location.hash.slice(1)).get('issuer');
if(linked&&/^(native|[a-zA-Z0-9]{1,12}:G[A-Z2-7]{55})$/.test(linked))$('issuer').add(new Option('Linked issuer',linked,true,true));
settings();
if(location.hash==='#decisions')location.replace('/workspace#decisions');
else run(review);
setInterval(()=>{if(!archived&&!dirty&&!busy&&document.visibilityState==='visible')run(review);},300000);
