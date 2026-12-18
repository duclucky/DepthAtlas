'use strict';
// Independent of the Market refresh timer and Planner's zero-budget goal check.
let healthEnabled=false;
const health={scan:null,focus:null,attention:false,plans:new Map(),running:false,auto:false,next:0,generation:0};
const healthActive=()=>healthEnabled&&ready&&window.location.hash==='#health';
const healthDelay=()=>[120,300,900].includes(+el('health-interval').value)?+el('health-interval').value*1000:120000;
const healthName=r=>r.base.code+' / '+r.quote.code;
const healthPct=x=>x==null?'—':(+x>0?'+':'')+format(x,3)+'%';
const healthHash=x=>typeof x==='string'&&/^[0-9a-f]{64}$/.test(x);
const healthNumber=x=>typeof x==='string'&&/^-?\d+(\.\d+)?$/.test(x)&&Number.isFinite(+x);
const healthSafe=r=>r?.network==='MAINNET'&&r.execution_authorized===false&&r.draft_authorized===false&&
  r.policy_id==='quotehive-stellar-freshness-v2';
function validHealth(r,live){
  const source=s=>s===null||healthHash(s.capture_id)&&s.freshness.policy_id===r.policy_id&&
    s.freshness.execution_authorized===false&&s.freshness.observed_ms===s.observed_ms&&
    Number.isSafeInteger(s.observed_ms)&&s.observed_ms<=r.analyzed_ms&&s.freshness.analyzed_ms===r.analyzed_ms&&
    s.freshness.capture_age_ms===r.analyzed_ms-s.observed_ms;
  return healthSafe(r)&&r.kind==='LIQUIDITY_HEALTH'&&r.claim_status==='INFERRED'&&
    r.methodology==='GEOMETRIC_RESERVE_INDEX_V1'&&healthHash(r.scan_id)&&Number.isSafeInteger(r.analyzed_ms)&&
    r.mode===(live?'LIVE':'SAVED')&&r.network_called===live&&Array.isArray(r.read_failures)&&
    r.rows.length===pairCatalog.length&&r.rows.every((row,i)=>{
      const p=pairCatalog[i];
      return p.id===row.pair_id&&sameAsset(p.base,row.base)&&sameAsset(p.quote,row.quote)&&
        ['CLEAR','WATCH','ALERT','INCOMPLETE'].includes(row.state)&&Array.isArray(row.alerts)&&Array.isArray(row.gaps)&&
        [row.previous,row.current].every(f=>source(f.native)&&source(f.soroban))&&
        (row.gaps.length?row.score===null&&['ALERT','INCOMPLETE'].includes(row.state):
         Number.isInteger(row.score)&&row.score>=0&&row.score<=100&&row.previous.native&&row.previous.soroban&&
         row.current.native&&row.current.soroban&&healthNumber(row.depth_change_pct))&&
        [row.depth_change_pct,row.top_share_pct].every(x=>x===null||healthNumber(x))&&
        row.pools.every(pool=>Object.hasOwn(labels,pool.venue)&&healthNumber(pool.base)&&healthNumber(pool.quote)&&
          [pool.base_change_pct,pool.quote_change_pct,pool.depth_change_pct].every(x=>x===null||healthNumber(x)));
    });
}
function healthControls(){
  const active=healthActive(), locked=health.running||!active;
  el('health-live').disabled=locked||!publicReads;
  el('health-saved').disabled=locked;
  el('health-toggle').disabled=!publicReads||!active||health.running&&!health.auto;
  el('health-interval').disabled=!publicReads||health.running;
  el('health-export').disabled=!health.scan||health.running;
  el('health-open').disabled=!health.focus||health.running;
  el('health-toggle').setAttribute('aria-pressed',String(health.auto));
  put('health-toggle',health.auto?'Pause monitoring':'Start monitoring');
  put('health-schedule',!publicReads?'Offline · saved comparisons only':!health.auto?'Paused':
    document.hidden?'Paused while hidden':health.running?'Scanning…':
    'Next scan in '+Math.max(0,Math.ceil((health.next-Date.now())/1000))+'s');
}
function inspectHealth(row){
  put('health-focus',row?healthName(row):'Choose a pair');
  const reasons=el('health-reasons'),pools=el('health-pools'),proof=el('health-evidence');
  for(const box of [reasons,pools,proof])box.replaceChildren();
  if(!row)return;
  if(!row.alerts.length&&!row.gaps.length)reasons.append(node('p','No threshold crossed in the observed pools.'));
  for(const kind of ['native','soroban']){
    const a=row.previous[kind],b=row.current[kind];
    reasons.append(node('p',(kind==='native'?'Native':'Soroban')+' · '+(a?stamp(a.observed_ms):'—')+
      ' → '+(b?stamp(b.observed_ms):'—')));
  }
  for(const a of row.alerts)reasons.append(node('p',a.level+' · '+readable(a.code)+(a.pool_id?' · '+a.pool_id.slice(0,8):''),'signal-'+a.level));
  for(const g of row.gaps)reasons.append(node('p','Gap · '+readable(g),'signal-INCOMPLETE'));
  for(const p of row.pools){
    const box=node('section');
    box.append(node('strong',labels[p.venue]+' · '+p.id.slice(0,8)),node('span','Depth '+healthPct(p.depth_change_pct)),
      node('p',row.base.code+' '+p.base+' ('+healthPct(p.base_change_pct)+')'),
      node('p',row.quote.code+' '+p.quote+' ('+healthPct(p.quote_change_pct)+')'));
    pools.append(box);
    proof.append(node('p',labels[p.venue]+' · ledger '+p.ledger+' · '+p.id));
  }
  proof.append(node('p','Base · '+asset(row.base)),node('p','Quote · '+asset(row.quote)));
  for(const key of ['current','previous'])for(const kind of ['native','soroban']){
    const s=row[key][kind];
    proof.append(node('p',key+' '+kind+' · '+(s?new Date(s.observed_ms).toISOString()+' · '+
      s.ledger_consistency+' · '+s.capture_id:'Unavailable')));
  }
}
function drawHealth(){
  const all=health.scan?.rows||[], rows=all.filter(r=>!health.attention||r.state!=='CLEAR');
  const stats=el('health-stats'),body=el('health-rows');
  stats.replaceChildren();body.replaceChildren();
  if(all.length)for(const state of ['ALERT','WATCH','INCOMPLETE','CLEAR']){
    const card=node('div','','signal-'+state);
    card.append(node('span',state),node('strong',all.filter(r=>r.state===state).length));
    stats.append(card);
  }
  const current=rows.find(r=>r.pair_id===health.focus)||rows.find(r=>r.state==='ALERT')||rows[0];
  health.focus=current?.pair_id;
  for(const r of rows){
    const tr=node('tr'),cell=node('td'),btn=node('button',healthName(r));
    btn.setAttribute('aria-pressed',String(r===current));
    btn.title=asset(r.base)+' / '+asset(r.quote);
    btn.addEventListener('click',()=>{health.focus=r.pair_id;drawHealth();});
    cell.append(btn);
    tr.append(cell,node('td',r.state,'signal-'+r.state),node('td',r.score??'—'),
      node('td',healthPct(r.depth_change_pct)),node('td',r.top_venue?
      labels[r.top_venue]+' · '+format(r.top_share_pct,1)+'%'+(r.gaps.length?' (partial)':''):'—'));
    body.append(tr);
  }
  el('health-empty').hidden=!all.length||!!rows.length;
  inspectHealth(current);drawTracked();healthControls();
}
function healthTrackLabel(r){
  const pin=health.plans.get(r?.pair_id);
  return !pin?'Stored in this tab until reload.':pin.plan_id===r.plan_id?'Tracking this plan in Health.':'Tracking will replace the earlier plan for this pair.';
}
function drawTracked(){
  const root=el('health-plans');
  root.replaceChildren();
  for(const [id,pin] of health.plans){
    const box=node('section'),remove=node('button','Stop tracking','secondary'),r=pin.result;
    remove.addEventListener('click',()=>{
      health.plans.delete(id);drawTracked();put('track-status',healthTrackLabel(plannerReport));
    });
    box.append(remove,node('strong',healthName(pairCatalog.find(p=>p.id===id))+' · '+objectiveLabel(pin.params.objective)+' · '+pin.plan_id.slice(0,8)),
      node('p',r?readable(r.state):pin.status,'plan-verdict'));
    if(r){
      box.append(node('p','Target ≤ '+r.limit_bps+' bps · Original '+format(r.original_bps,4)+' bps'));
      if(r.frozen)box.append(node('p','Prior weights now · '+readable(r.frozen.state)+' · '+
        (r.frozen.after_bps==null?'—':format(r.frozen.after_bps,4)+' bps')+(r.frozen.spent_quote_value==null?'':' · spend '+format(r.frozen.spent_quote_value))));
      const best=r.replacement;
      if(best){
        box.append(node('p','New grid result · '+format(best.worst_bps,4)+' bps · spend '+format(best.spent_quote)+' in quote value'));
        for(const a of best.allocations)box.append(node('p',labels[a.venue]+' · '+a.id.slice(0,8)+' · '+
          pin.weights.get(a.id)+'% → '+a.budget_percent+'% of budget'));
      }
    }
    root.append(box);
  }
}
async function reviewTracked(generation){
  for(const [id,pin] of health.plans){
    if(generation!==health.generation)return;
    const row=health.scan.rows.find(r=>r.pair_id===id),{params,plan_id}=pin;
    const current={pool_capture_id:params.pool_capture_id?row.current.native?.capture_id:null,
      soroban_capture_id:params.soroban_capture_id?row.current.soroban?.capture_id:null};
    if(Object.values(current).includes(undefined)){pin.status='Required source unavailable.';drawTracked();continue;}
    try{
      const r=await request('/api/health/review',{params,plan_id,current});
      if(generation!==health.generation)return;
      if(pin!==health.plans.get(id))continue;
      if(!healthSafe(r)||r.kind!=='PLAN_REVIEW'||r.network_called!==false||r.claim_status!=='ASSUMED'||
        r.pair_id!==id||r.plan_id!==plan_id||r.objective!==params.objective||!plannerSameTree(current,r.current)||
        !healthNumber(r.original_bps)||!healthNumber(r.limit_bps)||!['AWAITING_NEW_SOURCES','POOL_SET_CHANGED',
        'LEDGER_REGRESSION','FUNDING_SHORTFALL','NO_FUNDED_TARGET','REALLOCATE_TO_MEET','CAPITAL_SAVING',
        'LOWER_STRESS','WITHIN_TARGET'].includes(r.state))throw Error();
      const waiting=['AWAITING_NEW_SOURCES','POOL_SET_CHANGED','LEDGER_REGRESSION'].includes(r.state);
      if(r.limit_bps!==params.max_shortfall_bps||r.original_bps!==pin.original||
        (waiting?r.frozen!==null||r.replacement!==null:
          !['MET','MISSED','UNFUNDED'].includes(r.frozen?.state)||
          r.frozen.state!=='UNFUNDED'&&(!healthNumber(r.frozen.after_bps)||!healthNumber(r.frozen.spent_quote_value))||
          !healthNumber(r.replacement?.worst_bps)||!healthNumber(r.replacement.spent_quote)||
          r.replacement.allocations.length!==pin.weights.size||
          new Set(r.replacement.allocations.map(a=>a.id)).size!==pin.weights.size||
          !r.replacement.allocations.every(a=>pin.weights.has(a.id)&&Object.hasOwn(labels,a.venue)&&
            Number.isInteger(a.budget_percent)&&a.budget_percent>=0&&a.budget_percent<=100)))throw Error();
      pin.result=r;
    }catch{
      if(generation!==health.generation)return;
      pin.result=null;pin.status='Review unavailable. Check the plan and sources.';health.auto=false;
    }
    drawTracked();
  }
}
async function scanHealth(live){
  if(!healthActive()||health.running||live&&(!publicReads||document.hidden))return;
  const generation=++health.generation;
  const focus=health.focus;
  health.running=true;health.scan=null;
  for(const pin of health.plans.values()){pin.result=null;pin.status='Waiting for scan';}
  drawHealth();put('health-status',live?'Reading public reserves…':'Comparing saved captures…');
  try{
    const r=await request(live?'/api/health/live':'/api/health');
    if(generation!==health.generation)return;
    if(!validHealth(r,live))throw Error();
    health.scan=r;health.focus=focus;
    if(r.read_failures.length)health.auto=false;
    const times=r.rows.flatMap(row=>Object.values(row.current).filter(Boolean).map(s=>s.observed_ms));
    put('health-status',(live?'Mainnet scan':'Saved comparison')+' · analyzed '+stamp(r.analyzed_ms)+
      (times.length?' · Latest samples from '+stamp(Math.min(...times))+' to '+stamp(Math.max(...times)):'')+
      ' · Freshness v2 · independent source clocks'+(r.read_failures.length?' · Read unavailable for '+r.read_failures.join(', '):''));
    drawHealth();await reviewTracked(generation);
  }catch{
    if(generation!==health.generation)return;
    health.auto=false;health.scan=null;
    for(const pin of health.plans.values()){pin.result=null;pin.status='Scan unavailable';}
    put('health-status','Scan unavailable or invalid. Retry manually.');
  }finally{
    health.running=false;health.next=Date.now()+healthDelay();drawHealth();
  }
}
function pauseHealth(){
  health.auto=false;
  if(health.running){
    health.generation++;health.scan=null;
    for(const pin of health.plans.values()){pin.result=null;pin.status='Scan paused';}
    put('health-status','Paused. Run a scan to compare again.');drawHealth();
  }
  healthControls();
}
function openHealth(){
  if(!healthActive())return;
  health.focus=selectedPair.id;
  if(!health.scan||[...health.plans.values()].some(p=>p.pending)){
    for(const p of health.plans.values())p.pending=false;
    return scanHealth(false);
  }
  drawHealth();
}
async function healthTick(){
  healthControls();
  if(health.auto&&!document.hidden&&!health.running&&Date.now()>=health.next)await scanHealth(true);
}
function setupHealth(){
  click('health-saved',()=>{health.auto=false;return scanHealth(false);});
  click('health-live',()=>scanHealth(true));
  click('health-toggle',()=>{
    if(health.auto)return pauseHealth();
    if(!publicReads||!healthActive()||health.running||document.hidden)return;
    health.auto=true;return scanHealth(true);
  });
  on('health-interval','change',()=>{health.next=Date.now()+healthDelay();healthControls();});
  click('health-filter',()=>{
    health.attention=!health.attention;el('health-filter').setAttribute('aria-pressed',String(health.attention));drawHealth();
  });
  click('health-open',()=>{
    if(!health.focus||health.running||demoLoading||busy.size)return;
    choosePair(health.focus,false);window.location.hash='#planner';route();
    return useSaved();
  });
  click('track-plan',()=>{
    const r=plannerReport;
    if(!healthEnabled||!r?.recommendation||plannerBusy||demoLoading)return;
    health.plans.set(r.pair_id,{params:r.params,plan_id:r.plan_id,pending:true,status:'Waiting for scan',
      original:r.recommendation.worst_shortfall_bps,weights:new Map(r.recommendation.allocations.map(a=>[a.id,a.budget_percent]))});
    put('track-status',healthTrackLabel(r));drawTracked();
  });
  click('health-export',()=>{
    if(!health.scan||health.running)return;
    const url=URL.createObjectURL(new Blob([JSON.stringify(health.scan,null,2)+'\n'],{type:'application/json'}));
    const a=node('a');a.href=url;a.download='depthatlas-health-'+health.scan.scan_id.slice(0,12)+'.json';
    a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
  });
  window.addEventListener('pagehide',pauseHealth);
}
