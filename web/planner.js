'use strict';
// Pure planning UI. It submits scenario values and immutable capture IDs locally.
let plannerV3=false,plannerReady=false, plannerRevision=0, plannerBusy=false, plannerReport=null;
let plannerWatch={enabled:false,next:0,params:null,generation:0,busy:false};
let plannerCapInputs=new Map();
let demoCases=[],demoLoading=false,plannerV4=false;
const objectives=['capital','robust'];
const objectiveLabel=mode=>mode==='robust'?'Withstand volatility':'Save capital';
function describeObjective(){
  put('objective-help',el('planner-objective').value==='robust'?
    'Minimize the worst shortfall across six cases, even if that uses more capital. Includes a 25% liquidity withdrawal combined with a 20% price rise or fall.':
    'Use the lowest grid budget meeting the target across four standard cases. If none pass, minimize worst shortfall.');
}
function changeObjective(){
  if(!plannerV4)return;
  const hadReport=Boolean(plannerReport);
  describeObjective();
  invalidatePlanner('Priority changed. Evaluate again or load an example.',true);
  if(hadReport)return runPlanner();
}
function validObjective(r,p){
  if(!objectives.includes(p.objective)||r.objective!==p.objective)return false;
  if(!r.recommendation)return r.state==='NO_SUPPORTED_POOLS';
  const rows=r.objective_comparison,selected=rows?.[p.objective];
  const robust=p.objective==='robust',field=robust?'stressed':'standard';
  const required=r.recommendation.scenarios.filter(s=>s.required).map(s=>s.id);
  const decimal=v=>typeof v==='string'&&/^\d+\.\d{7}$/.test(v)&&Number.isFinite(Number(v));
  return objectives.every(k=>{
    const row=rows?.[k];
    return row&&decimal(row.spent_quote_value)&&decimal(row.standard_worst_bps)&&decimal(row.stressed_worst_bps)&&
      Number(row.standard_worst_bps)<=Number(row.stressed_worst_bps)&&
      typeof row.standard_target_met==='boolean'&&typeof row.stressed_target_met==='boolean'&&
      (!row.stressed_target_met||row.standard_target_met);
  })&&Number(rows.robust.stressed_worst_bps)<=Number(rows.capital.stressed_worst_bps)&&
    required.length===(robust?6:4)&&plannerSameTree(required,r.required_scenarios)&&
    selected.spent_quote_value===r.recommendation.spent_quote_value&&
    selected[field+'_worst_bps']===r.recommendation.worst_shortfall_bps&&
    selected[field+'_target_met']===r.recommendation.target_met&&
    plannerSameTree(selected.allocations,r.recommendation.allocations);
}
function renderDemoCases(data){
  if(data?.kind!=='DEPTHATLAS_OFFLINE_DEMO_CASES'||data.network!=='MAINNET'||data.execution_authorized!==false||
    data.input_claim_status!=='ASSUMED'||data.source_mode!=='SAVED_PUBLIC_CAPTURES'||
    !Array.isArray(data.cases)||data.cases.length!==3||new Set(data.cases.map(c=>c.id)).size!==3||
    data.cases.some(c=>!['missing-token','funded','pool-cap'].includes(c.id)||c.params?.pair_id!=='xlm-usdc'||
      (plannerV4?objectives.some(k=>!/^[a-f0-9]{64}$/.test(c.references?.[k]?.expected_plan_id)):
        !/^[a-f0-9]{64}$/.test(c.expected_plan_id))))throw new Error('Invalid demo cases');
  demoCases=data.cases;el('demo-panel').hidden=false;
  el('demo-cases').replaceChildren(...demoCases.map(c=>{
    const button=node('button',c.title,'secondary');button.type='button';
    button.addEventListener('click',()=>applyDemoCase(c));return button;
  }));
}
async function applyDemoCase(c){
  if(!ready||plannerBusy||demoLoading||busy.size)return;
  demoLoading=true;plannerLabels();
  const generation=marketGeneration,revision=plannerRevision;
  try{
    const archive=await request('/api/snapshots');
    if(generation!==marketGeneration||revision!==plannerRevision)throw new Error('Inputs changed while loading the example. Try again.');
    choosePair('xlm-usdc',false);
    for(const k of Object.keys(remote)){if(!archive[k])throw new Error('Example source unavailable');scope(archive[k],k);}
    if(pairCache){
      automatic=false;autoError=false;savedMode=true;pinnedDemo=true;manualReference=true;
      clearMarket();
    }
    for(const k of Object.keys(remote))display(k,archive[k],true);
    if(pairCache)for(const k of Object.keys(remote))update(k);
    const p=c.params;
    if(captures.pools!==p.pool_capture_id||captures.soroban!==p.soroban_capture_id)throw new Error('Example source mismatch');
    for(const [id,key] of [['budget','budget_quote'],['reference','reference_price'],['trade','trade_quote'],['limit','max_shortfall_bps']])
      el('planner-'+id).value=p[key];
    el('planner-aqua').checked=p.include_aquarius;
    resetPlannerInventory();renderPlannerCaps();
    for(const [key,value] of Object.entries(p.inventory))el('planner-'+key.replaceAll('_','-')).value=value;
    for(const cap of p.pool_limits){const entry=plannerCapInputs.get(cap.id);if(!entry)throw new Error('Example pool unavailable');entry.input.value=cap.max_quote_value;}
    invalidatePlanner('Example loaded. Evaluating saved sources…',true);
    put('demo-description',c.description+' Saved captures · assumed balances and price.');
    demoLoading=false;plannerLabels();
    await runPlanner({preventDefault(){}});
    if(plannerReport){
      const expected=plannerV4?c.references[plannerReport.objective]:c;
      if(plannerReport.plan_id!==expected.expected_plan_id||plannerReport.state!==expected.expected_state||
         plannerReport.recommendation?.spent_quote_value!==expected.expected_spent_quote){
        invalidatePlanner('Example result differs from its reference.');throw new Error('Example replay mismatch');
      }
      put('demo-description',c.description+' Reproduced reference plan '+expected.expected_plan_id.slice(0,12)+'. Saved captures · assumed inputs.');
    }
  }catch(e){put('demo-description','Example unavailable: '+e.message);}
  finally{demoLoading=false;plannerLabels();}
}
function plannerEligiblePools(){
  return matchingPools().filter(({p,venue})=>p.type==='constant_product'&&p.fee_bps!=null&&
    (venue==='native'||venue==='aquarius'&&el('planner-aqua').checked))
    .sort((a,b)=>Number(a.venue!=='native')-Number(b.venue!=='native')||a.p.id.localeCompare(b.p.id)).slice(0,3);
}
function resetPlannerInventory(){
  plannerCapInputs.clear();el('planner-pool-caps').replaceChildren();
  for(const id of ['planner-base-balance','planner-base-keep','planner-quote-balance','planner-quote-keep'])el(id).value='0';
}
function renderPlannerCaps(){
  const root=el('planner-pool-caps'),eligible=plannerEligiblePools();
  const current=new Set(eligible.map(({p})=>p.id));
  for(const [id,entry] of plannerCapInputs){
    entry.root.hidden=!current.has(id);
    entry.input.disabled=!current.has(id);
  }
  for(const {p,venue} of eligible){
    if(plannerCapInputs.has(p.id))continue;
    const box=node('div'),input=node('input'),label=node('label',labels[venue]+' · '+p.id.slice(0,8)+'…'+p.id.slice(-5));
    const id='planner-cap-'+p.id;
    label.setAttribute('for',id);input.id=id;input.type='text';
    input.inputMode='decimal';input.placeholder='Total budget';input.maxLength=30;
    input.setAttribute('pattern','[0-9]+(\\.[0-9]+)?');
    input.addEventListener('input',()=>invalidatePlanner('Pool capital limit changed. Evaluate again.',true));
    box.append(label,input);root.append(box);plannerCapInputs.set(p.id,{root:box,input});
  }
}
const plannerWatchDelay=()=>[60,120,300].includes(Number(el('planner-watch-interval').value))?
  Number(el('planner-watch-interval').value)*1000:120000;
function plannerAssetLabel(a){
  return a.code+(selectedPair.base.code===selectedPair.quote.code&&a.issuer?' ('+a.issuer.slice(0,5)+'…'+a.issuer.slice(-4)+')':'');
}
let manualReference=false;
function priceReference(){
  const mid=reports.market?.mid;
  if(mid&&Number(mid)>0)return {value:mid,label:'Book midpoint',at:reports.market.observed_ms};
  const last=reports.history?.series.short.at(-1);
  if(last&&Number(last.price)>0)return {value:last.price,label:'Last 5m VWAP · interval start',at:last.time};
  return null;
}
function syncReference(){
  if(manualReference)return;
  const source=priceReference();
  const input=el('planner-reference');
  // Decimal strings from Horizon can use scientific notation for small amounts.
  const raw=String(source?.value??'');
  const plain=/e/i.test(raw)?Number(raw).toFixed(12):raw;
  const [whole,fraction]=plain.split('.');
  const value=whole+(fraction?'.'+fraction.slice(0,12):'');
  if(input.value!==value){
    input.value=value;
    invalidatePlanner('Market reference updated. Evaluate again.',true);
  }
}
function plannerLabels(){
  const b=plannerAssetLabel(selectedPair.base),q=plannerAssetLabel(selectedPair.quote);
  put('planner-inventory-identity','Base '+asset(selectedPair.base)+' / Quote '+asset(selectedPair.quote));
  put('planner-budget-label','Added capital · '+q+' equivalent');
  put('planner-reference-label','Scenario reference · '+q+' per '+b);
  put('planner-trade-label','Trade size · '+q+' equivalent, each direction');
  for(const [side,code] of [['base',b],['quote',q]]){
    put('planner-'+side+'-balance-label',code+' balance');
    put('planner-'+side+'-keep-label',code+' to retain');
  }
  renderPlannerCaps();
  put('planner-sources',['pools','soroban'].map(k=>(k==='pools'?'Native':'Soroban')+' · '+
    (reports[k]?(saved[k]?'Saved snapshot · ':'Observed read · ')+stamp(reports[k].observed_ms)+' · '+age(reports[k].observed_ms):busy.has(k)?'Reading…':'Unavailable')).join(' / '));
  el('planner-read').disabled=!ready||!publicReads||busy.size>0||demoLoading;
  for(const button of el('demo-cases').children)button.disabled=!ready||plannerBusy||demoLoading||busy.size>0;
  el('planner-run').disabled=!ready||!plannerReady||plannerBusy||demoLoading||busy.has('pools')||busy.has('soroban')||
    pairCache&&(busy.size>0||pendingPair)||
    !captures.pools&&!captures.soroban;
  el('planner-use-reference').disabled=!reports.market?.mid;
  put('planner-reference-hint',reports.market?.mid?'Book midpoint '+reports.market.mid+' '+q+'/'+b+
    ' · '+stamp(reports.market.observed_ms)+'; a scenario reference, not an oracle price.':'Enter a scenario reference. No midpoint is available.');
  if(pairCache){
    const ref=priceReference();
    el('planner-use-reference').disabled=!ref||busy.size>0;
    put('planner-use-reference','Use market reference');
    put('planner-reference-hint',(manualReference?'Fixed scenario price · ':'Automatic price · ')+
      (ref?ref.label+' '+ref.value.slice(0,18)+' '+q+'/'+b+' · '+stamp(ref.at)+
        ' · Scenario assumption, oracle time unknown.':'Enter a price. No two-sided midpoint or recent 5m average.'));
    feedSummary();
  }
  el('planner-watch-toggle').disabled=!publicReads||!plannerReady||!plannerWatch.enabled&&!plannerReport?.recommendation;
}
function plannerStopWatch(message='Monitoring paused.'){
  plannerWatch.enabled=false;plannerWatch.generation++;
  el('planner-watch-toggle').setAttribute('aria-pressed','false');
  put('planner-watch-toggle','Start monitoring');
  put('planner-watch-status',message);
}
function invalidatePlanner(message,stop=false){
  if(demoCases.length)put('demo-description','Saved Mainnet captures, assumed balances and scenario price. Load an example to reproduce its reference plan.');
  plannerRevision++;plannerReport=null;
  el('planner-result').hidden=true;el('planner-download').disabled=true;el('efficiency').hidden=true;
  put('planner-status',message);put('planner-error','');
  if(stop)plannerStopWatch('Scenario changed. Evaluate again to monitor this goal.');
  plannerLabels();
}
function plannerParams(budget){
  return {...(plannerV4?{objective:el('planner-objective').value}:{}),pair_id:selectedPair.id,budget_quote:budget??el('planner-budget').value.trim(),
    reference_price:el('planner-reference').value.trim(),trade_quote:el('planner-trade').value.trim(),
    max_shortfall_bps:el('planner-limit').value.trim(),include_aquarius:el('planner-aqua').checked===true,
    pool_capture_id:captures.pools,soroban_capture_id:captures.soroban,
    inventory:{base_balance:el('planner-base-balance').value.trim(),base_keep:el('planner-base-keep').value.trim(),
      quote_balance:el('planner-quote-balance').value.trim(),quote_keep:el('planner-quote-keep').value.trim()},
    pool_limits:plannerEligiblePools().flatMap(({p})=>{
      const value=plannerCapInputs.get(p.id)?.input.value.trim();
      return value?[{id:p.id,max_quote_value:value}]:[];
    })};
}
function plannerSameTree(a,b){
  if(a===b)return true;
  if(!a||!b||typeof a!=='object'||typeof b!=='object'||Array.isArray(a)!==Array.isArray(b))return false;
  const keys=Object.keys(a);
  return keys.length===Object.keys(b).length&&keys.every(k=>Object.hasOwn(b,k)&&plannerSameTree(a[k],b[k]));
}
function plannerScope(r,params){
  const ids=[params.pool_capture_id,params.soroban_capture_id].filter(Boolean);
  if(r?.kind!=='LIQUIDITY_PLAN'||r.engine_version!==(plannerV4?'quotehive-liquidity-planner-v4':plannerV3?'quotehive-liquidity-planner-v3':'quotehive-liquidity-planner-v2')||
    plannerV4&&!validObjective(r,params)||efficiencyEnabled&&!validEfficiency(r)||
    plannerV3&&r.recommendation&&(!r.risk||!r.history||!r.legacy_comparison)||
    r.claim_status!=='ASSUMED'||r.calculation_status!=='OFFLINE_SIMULATION'||r.network!=='MAINNET'||
    r.pair_id!==params.pair_id||r.execution_authorized!==false||r.draft_authorized!==false||
    r.llm_used!==false||r.network_called!==false||r.freshness?.policy_id!=='quotehive-stellar-freshness-v2'||
    !/^[a-f0-9]{64}$/.test(r.plan_id)||!plannerSameTree(r.params,params)||
    !r.base||!r.quote||!sameAsset(r.base,selectedPair.base)||!sameAsset(r.quote,selectedPair.quote)||
    !Array.isArray(r.sources)||r.sources.length!==ids.length||r.sources.some(s=>!ids.includes(s.capture_id))||
    !ids.every(id=>r.sources.some(s=>s.capture_id===id)))
    throw new Error('The plan did not match this read-only scenario.');
}
async function plannerRequest(params){
  const path=plannerV4?'/api/liquidity-plan-v4':plannerV3?'/api/liquidity-plan-v3':'/api/liquidity-plan';
  const response=await fetch(path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(params)});
  const r=await response.json();
  if(!response.ok)throw new Error('Scenario or capture unavailable. Check positive reference/trade values, budget limits and read the selected pair again.');
  plannerScope(r,params);
  return r;
}
function plannerTable(id,rows){
  const root=el(id);root.replaceChildren();
  for(const values of rows){
    const tr=node('tr');tr.append(...values.map(v=>node('td',v)));root.append(tr);
  }
}
function showPlanner(r){
  plannerReport=r;el('planner-result').hidden=false;el('planner-download').disabled=false;
  const choice=r.recommendation;
  el('track-panel').hidden=!healthEnabled||!choice;
  put('track-status',healthTrackLabel(r));
  put('planner-before',r.baseline?format(r.baseline.worst_shortfall_bps,4)+' bps':'—');
  put('planner-after',choice?format(choice.worst_shortfall_bps,4)+' bps':'—');
  put('planner-used',choice?format(choice.spent_quote_value):null);put('planner-left',choice?format(choice.unallocated_quote_value):null);
  el('objective-panel').hidden=!plannerV4||!choice;
  if(plannerV4&&choice)renderObjectives(r);
  put('planner-status',!choice?'No supported pools in these captures.':plannerV4?
    objectiveLabel(r.objective)+' · '+(choice.target_met?'Target met across ':'No funded grid plan meets the target across ')+r.required_scenarios.length+' cases.':choice.target_met?
    'Funded plan meets the target in the required modeled scenarios.':'No funded grid allocation meets your target.');
  put('planner-explanation',!choice?'Read native pools for this pair. Aquarius constant-product pools require the explicit model assumption.':
    r.candidates_evaluated+' allocations evaluated on a '+(r.grid_step_percent??10)+'% capital grid across '+r.model_pools.length+
    (r.model_pools.length===1?' pool. ':' pools. ')+r.constraint_statistics.funded_candidates+
    ' candidates fit your entered holdings, retained amounts and pool caps. '+
    (r.objective==='robust'?'This plan minimizes the worst shortfall across six cases. Ties favor a lower grid budget.':
    choice.target_met?'The plan uses the lowest passing grid budget. Equal budgets favor lower shortfall.':
    'The selected funded plan minimizes the worst required shortfall on this grid. A finer search could change the result.')+
    ' Display values are rounded; the report retains full precision. Balances are manually provided and unverified.');
  el('risk-section').hidden=!plannerV3||!choice;
  initEfficiency(r);
  if(plannerV3&&choice)renderRisk(r);
  const funding=el('planner-funding');funding.replaceChildren();
  for(const [side,a] of [['base',r.base],['quote',r.quote]]){
    line(funding,plannerAssetLabel(a)+' spendable',r.inventory[side+'_available']);
    line(funding,plannerAssetLabel(a)+' retained minimum',r.inventory[side+'_keep']);
    line(funding,plannerAssetLabel(a)+' remaining balance',r.funding?.[side+'_remaining']??'Unknown');
  }
  const comparison=r.unconstrained_comparison,gaps=el('planner-gaps');gaps.replaceChildren();
  put('planner-comparison',comparison?'Comparison only. Ignoring holdings and pool caps, the best budget-only candidate has '+
    comparison.worst_shortfall_bps+' bps shortfall. '+(comparison.target_met?'It meets the modeled target.':'It does not meet the modeled target.')+
    ' This candidate is not the funded recommendation.':'No budget-only comparison available.');
  if(comparison){
    line(gaps,'Missing '+plannerAssetLabel(r.base),comparison.missing_base);
    line(gaps,'Missing '+plannerAssetLabel(r.quote),comparison.missing_quote);
    for(const cap of comparison.pool_limit_violations)line(gaps,'Pool cap exceeded',cap.id+' · '+cap.excess_quote_value+' '+r.quote.code);
  }
  plannerTable('planner-allocations',(choice?.allocations||[]).map(a=>{
    const model=r.model_pools.find(p=>p.id===a.id);
    return [labels[a.venue]+' · '+a.id+' · '+readable(model.model_status),format(a.quote_value)+' '+r.quote.code,
      format(a.add_base,4)+' '+r.base.code,format(a.add_quote,4)+' '+r.quote.code];
  }));
  plannerTable('planner-stress',(choice?.scenarios||[]).map(s=>{
    const before=r.baseline.scenarios.find(x=>x.id===s.id);
    const names={current:'Current liquidity',external_withdrawal_25pct:'Existing liquidity −25%',
      base_price_down_20pct:'Base price −20%',base_price_up_20pct:'Base price +20%',
      withdrawal_25pct_price_down_20pct:'Withdrawal 25% and price −20%',
      withdrawal_25pct_price_up_20pct:'Withdrawal 25% and price +20%',
      trade_size_4x:'Trade size ×4',largest_pool_unavailable:'Largest pool unavailable'};
    return [names[s.id]||readable(s.id),format(before.worst_shortfall_bps,4),format(s.worst_shortfall_bps,4),
      !s.available?'Unavailable':!s.required?'Diagnostic':Number(s.worst_shortfall_bps)<=Number(r.params.max_shortfall_bps)?'Within target':'Over target'];
  }));
  plannerTable('planner-frontier',r.frontier.map(v=>[v.budget_percent+'%',
    v.constraints_feasible?format(v.worst_shortfall_bps,4):'No funded candidate',
    v.constraints_feasible?format(v.spent_quote_value)+' '+r.quote.code:'—']));
  const evidence=el('planner-evidence');evidence.replaceChildren();
  evidence.append(node('p','Plan '+r.plan_id),node('p','Offline model · no LLM · no signing or submission'));
  if(choice)evidence.append(node('p','Largest modeled pool share: '+r.baseline.largest_modeled_pool_share_bps+
    ' bps before / '+choice.largest_modeled_pool_share_bps+' bps after. Only supported, selected model pools are counted.'));
  for(const s of r.sources)evidence.append(node('p','Capture '+s.capture_id+' · '+stamp(s.observed_ms)+' · '+s.ledger_consistency));
  for(const p of r.model_pools)evidence.append(node('p',labels[p.venue]+' · '+p.id+' · '+p.model_status));
  for(const p of r.excluded_pools)evidence.append(node('p','Excluded '+p.venue+' · '+p.id+' · '+readable(p.reason)));
  for(const a of r.assumptions)evidence.append(node('p',a));
  const link=node('a','Stellar constant-product formula ↗');link.href='https://github.com/stellar/stellar-protocol/blob/80a3e8547d2b93824525b4542f3bb2c951e08a05/core/cap-0038.md';
  link.target='_blank';link.rel='noopener noreferrer';evidence.append(link);
  plannerLabels();
}
async function runPlanner(event){
  event?.preventDefault();
  if(!ready||!plannerReady||plannerBusy||el('planner-run').disabled)return;
  plannerStopWatch('Monitoring paused while evaluating the scenario.');
  invalidatePlanner('Evaluating local capital scenarios…');
  const revision=plannerRevision,params=plannerParams();
  plannerBusy=true;plannerLabels();
  try{
    const r=await plannerRequest(params);
    if(revision!==plannerRevision)return;
    showPlanner(r);
    put('planner-watch-status',r.recommendation?'Goal ready. Monitoring is paused.':'No supported pool model to monitor.');
  }catch(e){
    if(revision===plannerRevision){invalidatePlanner('Assessment unavailable.');put('planner-error',e.message);put('planner-status','Assessment unavailable.');}
  }finally{plannerBusy=false;plannerLabels();renderEfficiency();}
}
function downloadPlanner(){
  if(!plannerReport)return;
  const url=URL.createObjectURL(new Blob([JSON.stringify(plannerReport,null,2)+'\n'],{type:'application/json'}));
  const a=node('a');a.href=url;a.download='depthatlas-liquidity-plan-'+plannerReport.plan_id.slice(0,12)+'.json';
  a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
}
function togglePlannerWatch(){
  if(!publicReads)return;
  if(plannerWatch.enabled){plannerStopWatch();return;}
  if(!plannerReport?.recommendation)return;
  if(pairCache)manualReference=true;
  plannerWatch={enabled:true,next:Date.now()+plannerWatchDelay(),params:{...plannerReport.params},
    generation:plannerWatch.generation+1,busy:false};
  put('planner-watch-toggle','Pause monitoring');el('planner-watch-toggle').setAttribute('aria-pressed','true');
  put('planner-watch-status','Monitoring armed. The reference price stays fixed at your scenario value.');
}
async function plannerTick(){
  if(!plannerWatch.enabled||plannerWatch.busy||!ready||document.hidden||window.location.hash!=='#planner'||
    Date.now()<plannerWatch.next||busy.size)return;
  const generation=plannerWatch.generation;
  plannerWatch.busy=true;
  put('planner-watch-status','Reading pools and checking the observed model…');
  try{
    await Promise.all(['pools','soroban'].map(refresh));
    if(!plannerWatch.enabled||generation!==plannerWatch.generation)return;
    const expected=plannerWatch.params;
    if(expected.pool_capture_id&&!captures.pools||expected.soroban_capture_id&&!captures.soroban)throw new Error('Source unavailable');
    const params={...expected,budget_quote:'0',pool_capture_id:captures.pools,soroban_capture_id:captures.soroban};
    const r=await plannerRequest(params);
    if(!plannerWatch.enabled||generation!==plannerWatch.generation)return;
    if(!r.baseline)throw new Error('No supported pools');
    const exceeded=Number(r.baseline.worst_shortfall_bps)>Number(params.max_shortfall_bps);
    put('planner-watch-status',(exceeded?'ALERT · Observed model exceeds your goal. ':'Within goal · ')+
      r.baseline.worst_shortfall_bps+' bps versus '+params.max_shortfall_bps+' bps · checked '+stamp(Date.now())+
      '. Reevaluate your capital plan with the new captures.');
    el('planner-watch-status').className=exceeded?'watch-alert':'';
    plannerWatch.next=Date.now()+plannerWatchDelay();
  }catch{plannerStopWatch('Monitoring paused after a source or model error. Read again and evaluate manually.');}
  finally{plannerWatch.busy=false;plannerLabels();}
}

function renderObjectives(r){
  const {capital,robust}=r.objective_comparison;
  const cell=(row,key)=>format(row[key+'_worst_bps'],4)+' bps · '+(row[key+'_target_met']?'Met':'Missed');
  plannerTable('objective-rows',objectives.map(k=>{
    const row=r.objective_comparison[k];
    return [objectiveLabel(k)+(k===r.objective?' · Selected':''),format(row.spent_quote_value)+' '+r.quote.code,
      cell(row,'standard'),cell(row,'stressed')];
  }));
  const extra=Number(robust.spent_quote_value)-Number(capital.spent_quote_value);
  const gain=Number(capital.stressed_worst_bps)-Number(robust.stressed_worst_bps);
  put('objective-delta','Withstand volatility changes capital by '+(extra>0?'+':'')+format(extra)+' '+r.quote.code+
    ' equivalent and reduces six-case shortfall by '+format(gain,4)+' bps.'+
    (!robust.stressed_target_met?' Even the best funded six-case result exceeds your limit.':''));
  put('stress-description',r.required_scenarios.length+
    ' required scenarios for this priority. Larger trades and a pool outage are diagnostics.');
}
function renderRisk(r){
  const risk=r.risk,h=r.history,legacy=r.legacy_comparison,values=el('risk-values');
  const share=x=>format(Number(x.largest_share_bps)/100)+'%';
  values.replaceChildren();
  put('risk-verdict',risk.headroom_bps+' bps of headroom against '+r.params.max_shortfall_bps+
    ' bps · limiting scenario · '+readable(risk.limiting_scenario));
  line(values,'Largest pool · before → after',share(risk.before)+' → '+share(risk.after));
  line(values,'Concentration (HHI) · before → after',format(risk.before.hhi,0)+' → '+format(risk.after.hhi,0)+' / 10,000');
  line(values,'New capital in top pool',risk.new_capital?share(risk.new_capital):'No new capital');
  put('risk-outages','Single pool outages · '+risk.single_pool_outages.map(x=>
    labels[x.venue]+' '+x.id.slice(0,6)+'… offline · '+(!x.available?'No route':
      format(x.worst_shortfall_bps,4)+' bps '+(x.target_met?'within target':'over target'))).join(' / ')+
    '. Diagnostics only. Higher HHI means more concentration among modeled pools.');
  put('grid-comparison',r.objective==='robust'?'Best six-case shortfall at each funded budget level.':
    'Previous 10% grid · '+format(legacy.spent_quote_value)+' '+r.quote.code+
    ' equivalent at '+format(legacy.worst_shortfall_bps,4)+' bps. Current '+r.grid_step_percent+
    '% grid · '+format(r.recommendation.spent_quote_value)+' at '+format(r.recommendation.worst_shortfall_bps,4)+' bps.');
  if(!efficiencyEnabled){
  const root=el('capital-curve'),costs=r.frontier.filter(x=>x.constraints_feasible).map(x=>Number(x.worst_shortfall_bps));
  const lo=Math.min(...costs),hi=Math.max(...costs);
  root.replaceChildren(...r.frontier.map(x=>{
    const bar=node('span'),cost=Number(x.worst_shortfall_bps);
    bar.title=x.budget_percent+'% · '+(x.constraints_feasible?x.worst_shortfall_bps+' bps':'Unfunded');
    bar.className=!x.constraints_feasible?'unfunded':cost<=Number(r.params.max_shortfall_bps)?'pass':'miss';
    bar.style.height=x.constraints_feasible?(hi===lo?50:5+95*(cost-lo)/(hi-lo))+'%':'3px';
    return bar;
  }));
  put('curve-caption','Budget 0–'+r.frontier.at(-1).budget_percent+'% · shortfall '+format(lo,4)+'–'+format(hi,4)+
    ' bps. Lower is better. Green meets target, red misses, grey is unfunded. Exact values below.');
  }
  put('planner-history-title','Historical check · '+plannerAssetLabel(r.base)+' / '+plannerAssetLabel(r.quote));
  el('history-detail').hidden=!h.price_risk;
  if(!h.price_risk){
    put('history-summary',h.state==='ARCHIVE_INVALID'?'Archive verification failed. Historical results withheld.':
      'No matched later reserve series for these captures. Historical replay is available for the pinned XLM / Circle USDC examples.');
    return;
  }
  const n=h.counts.MET+h.counts.MISSED;
  put('history-summary',(plannerV4?objectiveLabel(r.objective)+' · '+r.required_scenarios.length+' cases · ':'')+h.counts.MET+' of '+n+' funded observations met the target · '+h.counts.UNFUNDED+
    ' unfunded · '+h.counts.POOL_SET_CHANGED+' changed pool sets. Frozen budget weights, repriced deposits and fixed scenario reference. Separate source clocks. No trades executed.');
  if(h.six_case_counts){
    const tally=k=>{
      const x=h.six_case_counts[k];
      return objectiveLabel(k)+' · '+x.MET+'/'+(x.MET+x.MISSED)+' funded passes, '+x.UNFUNDED+' unfunded, '+x.POOL_SET_CHANGED+' changed pool sets';
    };
    put('history-summary',el('history-summary').textContent+' Both plans under all six cases — '+objectives.map(tally).join(' / ')+'.');
  }
  plannerTable('history-replay',h.rows.map(x=>[stamp(x.observed_ms),x.before_bps?format(x.before_bps,4):'—',
    x.after_bps?format(x.after_bps,4):'—',readable(x.state),
    format(x.source_skew_ms/1000,1)+'s apart · '+x.sources.map(s=>readable(s.ledger_consistency)).join(' / ')]));
  const p=h.price_risk,pct=x=>x===null?'Unavailable':format(Number(x)/100)+'%';
  put('price-risk','Earlier hourly trade averages · '+p.hours_observed+'/'+p.hours_expected+
    ' hours through '+stamp(p.window_end_ms)+' · peak-to-trough decline '+pct(p.max_drawdown_bps)+
    ' · largest absolute hourly change '+pct(p.max_abs_hourly_move_bps)+'. Price history is separate from the later reserve checks.');
}


// The two curves optimize different loss functions on the same funded grid.
// Convert the seven-place conservative scores to integers for exact comparisons.
let efficiencyEnabled=false,efficiencyAnchor=0;
const scoreUnits=x=>Math.round(Number(x)*1e7);
function marginalBoundary(points,percent){
  if(points.length<3||points.some(p=>!p)||scoreUnits(points[1].gain_bps)<=0)return null;
  let last=1;
  for(let i=2;i<points.length;i++){
    if(scoreUnits(points[i].gain_bps)*100>=scoreUnits(points[1].gain_bps)*percent)last=i;
  }
  return last===points.length-1?null:last;
}
function validEfficiency(r){
  const e=r.efficiency;
  if(!r.recommendation)return e===null;
  const step=r.grid_step_percent;
  if(!Array.isArray(r.frontier)||!r.frontier[0]?.constraints_feasible||
     r.frontier.some((p,i)=>p.budget_percent!==i*step))return false;
  const last=r.frontier.filter(p=>p.constraints_feasible).at(-1)?.budget_percent;
  if(!e||e.version!==1||e.method!=='FUNDED_BUDGET_CEILING'||![1,5].includes(step)||
    step!==e.step_percent||e.marginal_floor_percent!==95||!Number.isInteger(last)||last<0||last>100||
    last!==e.max_funded_percent||!plannerSameTree(e.pool_ids,r.model_pools.map(p=>p.id)))return false;
  const decimal=v=>typeof v==='string'&&/^\d+\.\d{7}$/.test(v)&&Number.isFinite(Number(v));
  const funded=r.frontier.slice(0,last/step+1);
  return objectives.every(mode=>{
    const curve=e.curves?.[mode],rows=curve?.points,decision=r.objective_comparison[mode];
    if(!Array.isArray(rows)||rows.length!==last/step+1)return false;
    let min=Infinity;
    for(const [i,p] of rows.entries()){
      if(!funded[i].constraints_feasible){if(p!==null)return false;continue;}
      min=Math.min(min,scoreUnits(funded[i].worst_shortfall_bps));
      const prev=rows[i-1];
      if(!p||p.ceiling_percent!==i*step||!Number.isInteger(p.assigned_percent)||
        p.assigned_percent<0||p.assigned_percent>p.ceiling_percent||
        !decimal(p.worst_bps)||Number(p.worst_bps)>10000||!decimal(p.spent_quote)||
        typeof p.ceiling_quote!=='string'||!/^\d+(?:\.\d+)?$/.test(p.ceiling_quote)||!Number.isFinite(Number(p.ceiling_quote))||
        Math.abs(Number(p.ceiling_quote)-Number(r.params.budget_quote)*(i*step/100))>0.000001||
        Number(p.spent_quote)>Number(p.ceiling_quote)+0.000001||
        !Array.isArray(p.pool_quote)||p.pool_quote.length!==e.pool_ids.length||!p.pool_quote.every(decimal)||
        Math.abs(p.pool_quote.reduce((n,v)=>n+Number(v),0)-Number(p.spent_quote))>0.000001||
        !Array.isArray(p.weights)||p.weights.length!==e.pool_ids.length||
        p.weights.some(n=>!Number.isInteger(n)||n<0||n%step!==0)||
        p.weights.reduce((n,v)=>n+v,0)!==p.assigned_percent||
        p.target_met!==(scoreUnits(p.worst_bps)<=scoreUnits(r.params.max_shortfall_bps))||
        (prev?(!decimal(p.gain_bps)||scoreUnits(prev.worst_bps)-scoreUnits(p.worst_bps)!==scoreUnits(p.gain_bps)):p.gain_bps!==null)||
        (mode===r.objective&&scoreUnits(p.worst_bps)!==min)||
        (mode==='robust'&&Number(p.worst_bps)<Number(e.curves.capital.points[i].worst_bps)))return false;
    }
    const boundary=marginalBoundary(rows,e.marginal_floor_percent);
    const chosen=rows[decision.assigned_budget_percent/step];
    return chosen?.spent_quote===decision.spent_quote_value&&
      chosen?.worst_bps===decision[mode==='robust'?'stressed_worst_bps':'standard_worst_bps']&&
      plannerSameTree(chosen.weights,decision.allocations.map(a=>a.budget_percent))&&
      curve.first_target_percent===(rows.find(p=>p?.target_met)?.ceiling_percent??null)&&
      curve.diminishing_after_percent===(boundary===null?null:boundary*step);
  });
}
function svgPart(tag,attrs){
  const part=document.createElementNS('http://www.w3.org/2000/svg',tag);
  for(const [name,value] of Object.entries(attrs))part.setAttribute(name,String(value));
  return part;
}
function drawEfficiency(e,idx,boundary,limit){
  const root=el('eff-chart'),n=e.curves.capital.points.length-1;
  const scores=objectives.flatMap(m=>e.curves[m].points.filter(Boolean).map(p=>Number(p.worst_bps)));
  const low=Math.min(...scores),high=Math.max(...scores),pad=Math.max((high-low)*.1,.0000001);
  const lo=Math.max(0,low-pad),hi=high+pad;
  const x=i=>n?8+584*i/n:300,y=s=>170-160*(s-lo)/(hi-lo);
  const parts=[];
  const line=(x1,y1,x2,y2,cls)=>parts.push(svgPart('line',{x1,y1,x2,y2,class:cls}));
  for(let i=0;i<=4;i++)line(0,10+40*i,600,10+40*i,'eff-grid');
  for(const mode of objectives){
    let path='',start=true;
    const rows=e.curves[mode].points;
    for(const [i,p] of rows.entries()){
      if(!p){start=true;continue;}
      path+=(start?'M':'L')+x(i)+' '+y(Number(p.worst_bps))+' ';
      if(start&&!rows[i+1])parts.push(svgPart('circle',{cx:x(i),cy:y(Number(p.worst_bps)),r:4,class:mode}));
      start=false;
    }
    parts.push(svgPart('path',{d:path,class:mode}));
  }
  if(limit!==null&&limit>=lo&&limit<=hi)line(0,y(limit),600,y(limit),'eff-target');
  if(boundary!==null)line(x(boundary),8,x(boundary),172,'eff-boundary');
  line(x(idx),5,x(idx),175,'eff-cursor');
  for(const mode of objectives){
    const p=e.curves[mode].points[idx];
    if(p)parts.push(svgPart('circle',{cx:x(idx),cy:y(Number(p.worst_bps)),r:5,class:mode}));
  }
  root.replaceChildren(...parts);
  const decimals=hi-lo<.01?7:hi-lo<5?4:2;
  put('eff-top',format(hi,decimals));put('eff-bottom',format(lo,decimals));
  put('eff-end',n?e.max_funded_percent+'% of total budget':'Zero allocation only');
  return limit!==null&&(limit<lo||limit>hi);
}
function initEfficiency(r){
  const visible=efficiencyEnabled&&Boolean(r?.efficiency);
  el('efficiency').hidden=!visible;
  for(const k of ['legacy-curve-title','capital-curve','curve-caption','grid-comparison'])el(k).hidden=visible;
  if(!visible)return;
  const e=r.efficiency;
  const slider=el('eff-budget');
  slider.max=String(e.max_funded_percent);slider.step=String(e.step_percent);
  slider.value=String(r.objective_comparison[r.objective].assigned_budget_percent);
  slider.disabled=!e.max_funded_percent;
  efficiencyAnchor=Number(slider.value)/e.step_percent;
  el('eff-floor').value=String(e.marginal_floor_percent);
  el('eff-floor').disabled=e.max_funded_percent<2*e.step_percent;
  const bounds=objectives.flatMap(k=>e.curves[k].points.filter(Boolean).map(p=>Number(p.worst_bps)));
  const risk=el('eff-risk'),target=Number(r.params.max_shortfall_bps);
  const margin=Math.max(.001,(Math.max(...bounds)-Math.min(...bounds))*.1);
  risk.min=Math.max(0,Math.min(...bounds,target)-margin).toFixed(7);
  risk.max=Math.min(5000,Math.max(...bounds,target)+margin).toFixed(7);
  risk.value=el('eff-limit').value=String(target);
  renderEfficiency();
}
function previewLimit(){
  const s=el('eff-limit').value;
  return /^\d+(?:\.\d{1,7})?$/.test(s)&&Number(s)<=5000?Number(s):null;
}
function renderEfficiency(){
  const r=plannerReport,e=r?.efficiency;
  if(!efficiencyEnabled||!e)return;
  const rows=e.curves[r.objective].points,step=e.step_percent;
  const idx=Number(el('eff-budget').value)/step,point=rows[idx];
  const limit=previewLimit(),threshold=Number(el('eff-floor').value);
  const first=limit===null?null:rows.find(p=>p&&scoreUnits(p.worst_bps)<=scoreUnits(limit));
  const boundary=marginalBoundary(rows,threshold);
  const outside=drawEfficiency(e,idx,boundary,limit);
  const unit=plannerAssetLabel(r.quote),amount=v=>format(v,Number(v)>0&&Number(v)<.01?7:2)+' '+unit;
  const score=v=>format(v,7)+' bps';
  const cost=i=>amount(rows[i].ceiling_quote);
  const goal=r.objective==='robust'?'Six cases':'Four cases';
  put('eff-scope',goal+' selected · Worst shortfall in bps, lower is better. Each curve uses its best funded mix up to the ceiling. Grid step '+step+'%.'+
    (Number(r.params.budget_quote)===0?' Zero budget.':e.max_funded_percent<100?' Holdings or pool limits restrict higher allocations.':''));
  put('eff-amount',point?cost(idx)+' · '+point.ceiling_percent+'%':'Unfunded');
  el('eff-budget').setAttribute('aria-valuetext',el('eff-amount').textContent);
  put('eff-floor-value',threshold+'% of the first step');
  for(const [mode,id] of [['capital','four'],['robust','six']]){
    const p=e.curves[mode].points[idx];
    put('eff-'+id,p?score(p.worst_bps):'Unfunded');
    put('eff-'+id+'-cost',p?amount(p.spent_quote)+' used'+(limit===null?'':scoreUnits(p.worst_bps)<=scoreUnits(limit)?' · Met':' · Missed'):'No feasible allocation');
  }
  put('eff-target',limit===null?'Enter 0 to 5,000 bps with up to 7 decimals.':
    (first?goal+' · First passing ceiling '+amount(first.ceiling_quote)+' ('+first.ceiling_percent+'%).':
      goal+' · No funded ceiling meets this limit. Best result '+score(rows.at(-1).worst_bps)+'.')+
      (outside?' Limit outside chart range.':''));
  el('eff-first').disabled=!first;el('eff-first').value=String(first?.ceiling_percent??0);
  el('eff-knee').disabled=boundary===null;el('eff-knee').value=String((boundary??0)*step);
  el('eff-next').disabled=!rows[idx+1];
  el('eff-apply').disabled=limit===null||scoreUnits(limit)===scoreUnits(r.params.max_shortfall_bps)||plannerBusy;
  put('eff-turn',boundary===null?'No sustained drop detected at this threshold, or insufficient funded steps.':
    'After '+cost(boundary)+' ('+boundary*step+'%), every remaining step improves by less than '+threshold+
    '% of the first gain of '+score(rows[1].gain_bps)+'. Dotted marker · heuristic only.');
  const next=rows[idx+1],end=rows.at(-1);
  put('eff-marginal',point&&next?'Next '+amount(Number(r.params.budget_quote)*step/100)+' of budget · '+score(next.gain_bps)+' improvement':
    point?'Highest funded ceiling reached':'No funded point at this level');
  put('eff-gain',point?'Improvement from zero '+score((scoreUnits(rows[0].worst_bps)-scoreUnits(point.worst_bps))/1e7)+
    ' · Remaining improvement through '+cost(rows.length-1)+' is '+score((scoreUnits(point.worst_bps)-scoreUnits(end.worst_bps))/1e7)+'.':'');
  const anchor=rows[efficiencyAnchor];
  el('eff-pin').disabled=!point||idx===efficiencyAnchor;
  if(anchor&&point){
    const delta=Number(point.spent_quote)-Number(anchor.spent_quote);
    const improvement=(scoreUnits(anchor.worst_bps)-scoreUnits(point.worst_bps))/1e7;
    put('eff-compare',rows.length===1?'No higher funded step to compare.':idx===efficiencyAnchor?'Comparison starts at '+cost(idx)+'. Move the budget slider to compare.':
      'Compared with '+cost(efficiencyAnchor)+' of budget · '+amount(Math.abs(delta))+(delta<0?' less':' more')+
      ' used · '+score(Math.abs(improvement))+(improvement<0?' worse':improvement>0?' better':' change')+'.');
  }else put('eff-compare','');
  const mix=point?.weights.flatMap((w,i)=>w?[labels[r.model_pools[i].venue]+' '+e.pool_ids[i].slice(0,6)+'… · '+amount(point.pool_quote[i])]:[]);
  put('eff-mix',point?goal+' · '+(mix.length?mix.join(' / '):'No added capital'):'');
}
function setupEfficiency(){
  for(const id of ['eff-budget','eff-floor'])on(id,'input',renderEfficiency);
  on('eff-risk','input',()=>{el('eff-limit').value=Number(el('eff-risk').value).toFixed(7);renderEfficiency();});
  on('eff-limit','input',()=>{
    const limit=previewLimit(),slider=el('eff-risk');
    if(limit!==null){
      slider.min=String(Math.min(limit,Number(slider.min)));slider.max=String(Math.max(limit,Number(slider.max)));
      slider.value=String(limit);
    }
    renderEfficiency();
  });
  for(const id of ['eff-first','eff-knee','eff-next'])click(id,()=>{
    if(el(id).disabled||!plannerReport?.efficiency)return;
    const slider=el('eff-budget');
    slider.value=id==='eff-next'?String(Number(slider.value)+Number(slider.step)):el(id).value;
    renderEfficiency();
  });
  click('eff-reset',()=>initEfficiency(plannerReport));
  click('eff-pin',()=>{
    if(!plannerReport?.efficiency||el('eff-pin').disabled)return;
    efficiencyAnchor=Number(el('eff-budget').value)/plannerReport.efficiency.step_percent;
    renderEfficiency();
  });
  on('eff-chart','click',event=>{
    if(!plannerReport?.efficiency)return;
    const rect=el('eff-chart').getBoundingClientRect(),slider=el('eff-budget');
    if(!rect.width)return;
    const ratio=Math.max(0,Math.min(1,((event.clientX-rect.left)/rect.width*600-8)/584));
    slider.value=String(Math.round(ratio*Number(slider.max)/Number(slider.step))*Number(slider.step));
    renderEfficiency();
  });
  click('eff-apply',()=>{
    const limit=previewLimit();
    if(limit===null||!plannerReport?.efficiency||plannerBusy||el('eff-apply').disabled||el('planner-run').disabled)return;
    el('planner-limit').value=limit.toFixed(7);
    invalidatePlanner('Shortfall limit updated.',true);
    return runPlanner();
  });
}
