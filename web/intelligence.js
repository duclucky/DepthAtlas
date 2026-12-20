'use strict';
const analysisUI={enabled:false,epoch:0,history:null,busy:false,next:0,watch:false,publicResult:false};
const reviewHere=()=>window.location.hash==='#strategy'&&!document.hidden;
const reviewUsdc=x=>format(x,2)+' USDC';
const reviewTime=ms=>new Date(ms).toISOString().slice(5,16).replace('T',' ')+' UTC';
function stopReview(){
  analysisUI.watch=false;analysisUI.epoch++;analysisUI.busy=false;
  el('intel-monitor').checked=false;
  if(lab.mode==='intelligence'&&lab.running)lab.version++;
}
function switchReview(mode){
  stopReview();
  el('history-panel').hidden=mode!=='timeline';
  el('lab-workspace').hidden=mode==='timeline';
  el('intel-input').hidden=mode!=='intelligence';
  el('lab-reserves').hidden=mode==='intelligence';
  if(mode==='timeline')return refreshTimeline();
}
function resetReview(){
  stopReview();
  const archived=el('intel-source').value!=='history';
  el('intel-days').disabled=el('intel-monitor').disabled=archived;
  el('intel-public').hidden=archived||!publicReads;
  el('intel-wallet').disabled=lab.running||archived||!publicReads;
}
function reviewParams(){
  return {portfolio:{...labParams(),source:'bundle'},dataset:el('intel-source').value,days:+el('intel-days').value,
    native_pct:labInteger('intel-native'),fixed_usdc:el('intel-fixed').value.trim(),
    turnover_bps:el('intel-rate').value.trim(),trades_per_pair:labInteger('intel-trades')};
}
function localJSON(name,report){
  const url=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)+'\n'],{type:'application/json'}));
  const a=node('a');a.href=url;a.download='depthatlas-'+name+'-'+report.analyzed_ms+'.json';
  a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
}
function downloadReview(){
  if(lab.result&&!lab.running&&!analysisUI.publicResult&&plannerSameTree(reviewParams(),lab.result.params))
    localJSON('intelligence',lab.result);
}
function setupIntelligence(){
  analysisUI.enabled=true;
  el('lab-timeline').hidden=el('lab-intelligence').hidden=false;
  for(const p of pairCatalog){
    const option=node('option',labLabel({...p,pair_id:p.id}));
    option.value=p.id;el('history-pair').append(option);
  }
  el('history-pair').value=selectedPair.id;
  click('lab-timeline',()=>labMode('timeline'));
  click('lab-intelligence',()=>labMode('intelligence'));
  click('history-refresh',refreshTimeline);
  click('history-export',()=>{if(analysisUI.history)localJSON('history',analysisUI.history);});
  for(const id of ['history-pair','history-days'])on(id,'change',refreshTimeline);
  for(const id of ['source','days','native','fixed','rate','trades','address']){
    on('intel-'+id,'input',invalidateLab);on('intel-'+id,'change',invalidateLab);
  }
  click('intel-wallet',()=>runReview(true));
  on('intel-monitor','change',()=>{
    analysisUI.watch=el('intel-monitor').checked&&el('intel-source').value==='history';
    if(analysisUI.watch)return runReview(false);
    put('lab-status','Monitoring paused.');
  });
  window.addEventListener('pagehide',stopReview);
}
async function reviewTick(){
  if(!reviewHere()||Date.now()<analysisUI.next)return;
  if(lab.mode==='timeline'&&!analysisUI.busy&&analysisUI.history)await refreshTimeline();
  if(lab.mode==='intelligence'&&analysisUI.watch&&!lab.running)await runReview(false,true);
}
async function refreshTimeline(){
  if(!analysisUI.enabled||lab.mode!=='timeline')return;
  const epoch=++analysisUI.epoch,pair=el('history-pair').value,days=+el('history-days').value;
  analysisUI.busy=true;analysisUI.history=null;
  el('history-export').disabled=el('history-refresh').disabled=true;
  el('history-body').replaceChildren();put('history-info','Reading local archive…');
  try{
    const r=await request('/api/engine?pair='+encodeURIComponent(pair)+'&days='+days);
    if(epoch!==analysisUI.epoch)return;
    const p=pairCatalog.find(x=>x.id===pair);
    if(!healthSafe(r)||r.kind!=='MARKET_HISTORY'||r.network_called!==false||r.pair_id!==pair||
       !sameAsset(p.base,r.base)||!sameAsset(p.quote,r.quote)||r.days!==days||r.expected!==days*288||
       r.step_ms!==300000||r.points.length>r.expected||r.points.some((x,i)=>x.slot%r.step_ms||
          x.slot<r.start_ms||x.slot>r.end_slot_ms||i&&x.slot<=r.points[i-1].slot||
          [x.price,x.depth,x.top_pct,x.volume].some(v=>v!==null&&!healthNumber(v))))throw Error();
    drawTimeline(r);analysisUI.history=r;el('history-export').disabled=false;
  }catch{
    if(epoch===analysisUI.epoch)put('history-info','History unavailable or invalid. Check the recorder and refresh manually.');
  }finally{
    if(epoch===analysisUI.epoch){
      analysisUI.busy=false;analysisUI.next=Date.now()+60000;el('history-refresh').disabled=false;
    }
  }
}
function timelineGraph(root,r,field,title,color){
  const series=r.points.filter(x=>x[field]!==null),box=node('article');
  box.append(node('small',title));
  if(!series.length){box.append(node('p','No observations'));root.append(box);return;}
  const vals=series.map(x=>Number(x[field])),lo=Math.min(...vals),hi=Math.max(...vals);
  const svg=svgPart('svg',{viewBox:'0 0 380 90',role:'img','aria-label':title});
  const start=r.points[0].slot,end=r.points.at(-1).slot;
  const x=p=>8+364*(p.slot-start)/Math.max(r.step_ms,end-start);
  const y=p=>hi===lo?45:80-70*(+p[field]-lo)/(hi-lo);
  const path=series.map((p,i)=>(i&&p.slot-series[i-1].slot===r.step_ms?'L':'M')+
    x(p).toFixed(2)+' '+y(p).toFixed(2)).join(' ');
  svg.append(svgPart('path',{d:path,stroke:'var(--'+color+')'}));
  for(let i=0;i<series.length;i++){
    const p=series[i];
    if(series.length>300&&i!==series.length-1&&series[i+1].slot-p.slot===r.step_ms)continue;
    const dot=svgPart('circle',{cx:x(p),cy:y(p),r:2.6,stroke:'none',fill:'var(--'+color+')'});
    const tip=svgPart('title',{});tip.textContent=reviewTime(p.slot)+' · '+p[field];dot.append(tip);svg.append(dot);
  }
  const digits=field==='price'?8:3;
  box.append(node('strong',r.points.at(-1)[field]===null?'—':format(r.points.at(-1)[field],digits)),svg,
    node('small',format(lo,digits)+' – '+format(hi,digits)+' · '+series.length+' samples'));
  root.append(box);
}
function drawTimeline(r){
  const root=el('history-body');
  if(!r.latest){
    put('history-info','No valid local samples yet. '+r.damaged+' damaged · '+r.interrupted+' interrupted. Use the archived Portfolio intelligence demo or start the recorder.');
    return;
  }
  put('history-info',(r.archived?'Archived replay | ':'')+(r.stalled?'Recording gap · ':'')+readable(r.last_state)+' · '+r.slots+' / '+r.expected+
    ' slots · '+r.missing+' unrecorded · '+r.partial+' partial · '+r.interrupted+' interrupted · '+r.damaged+
    ' damaged · '+r.bars+' volume records · '+r.adjacent+' adjacent pairs of samples');
  root.append(node('h3',labLabel(r)+' · '+reviewTime(r.points[0].slot)+' → '+reviewTime(r.points.at(-1).slot)));
  const charts=node('div','','history-charts');
  timelineGraph(charts,r,'price','Native reserve price · '+r.quote.code,'gold');
  if(r.recovery?.kind==='HORIZON_EFFECTS_V1'&&r.recovery.points?.length){
    const points=r.recovery.points,summary=points.filter(p=>p.price!=null).length+' reconstructed reserve points · '+points.filter(p=>p.volume!=null).length+' recovered trade intervals';
    root.append(node('p',summary+' · Horizon history, separate from original recordings.','rd-note'));
    if(points.some(p=>p.price!=null))timelineGraph(charts,{...r,points},'price','Reconstructed native price · '+r.quote.code,'dim');
    if(points.some(p=>p.volume!=null))timelineGraph(charts,{...r,points},'volume','Recovered trade volume · '+r.base.code,'dim');
  }
  timelineGraph(charts,r,'volume','Prior 5 min volume · '+r.base.code,'green');
  timelineGraph(charts,r,'depth','Observed depth index','dim');
  timelineGraph(charts,r,'top_pct','Largest venue · %','gold');
  root.append(charts,node('h3','Latest recorded reserves · '+stamp(r.latest.observed_ms)));
  labTable(root,['Pair','Native price','Depth index','Top venue','5 min volume','Coverage'],r.latest.rows.map(x=>{
    const p=pairCatalog.find(t=>t.id===x.pair_id),btn=node('button',labLabel({...p,pair_id:p.id}));
    btn.setAttribute('aria-pressed',String(x.pair_id===r.pair_id));
    btn.addEventListener('click',()=>{el('history-pair').value=x.pair_id;return refreshTimeline();});
    return [btn,x.native_price?format(x.native_price,8):'—',x.depth?format(x.depth):'—',
      x.top_venue?labels[x.top_venue]+' '+format(x.top_pct,2)+'%':'—',
      x.bar?.base_volume?format(x.bar.base_volume,4):x.bar?'No record':'Unavailable',
      x.coverage.length?readable(x.coverage.join(' · ')):'Within sample'];
  }));
  const alerts=r.points.filter(p=>p.alerts.length||p.gaps.length);
  root.append(node('h3','Anomalies and coverage warnings · '+alerts.length+' samples'));
  if(alerts.length)labTable(root,['Slot UTC','Signal','Depth Δ'],alerts.slice(-12).reverse().map(p=>[
    reviewTime(p.slot),[...p.alerts,...p.gaps].map(readable).join(' · '),healthPct(p.depth_change_pct)]));
  const last=r.latest.rows.find(x=>x.pair_id===r.pair_id);
  root.append(node('h3','Pool evidence'),node('p',asset(r.base)+' / '+asset(r.quote)));
  labTable(root,['Venue','Ledger','Base reserve','Quote reserve','Pool ID'],last.pools.map(p=>[
    labels[p.venue],p.ledger,p.base,p.quote,p.id]));
  for(const key of [r.pair_id,'soroban']){
    const s=r.latest.sources[key];
    if(s)root.append(node('p',key+' · '+stamp(s.observed_ms)+' · '+s.ledger_consistency+' · '+s.capture_id));
  }
}

function validReview(r,p,account){
  if(!healthSafe(r)||r.kind!=='PORTFOLIO_INTELLIGENCE'||r.mode!=='OFFLINE_SIMULATION'||
     r.network_called!==account||!plannerSameTree(p,r.params)||!healthHash(r.report_id)||r.claim_status!=='ASSUMED')return false;
  const validSource=s=>healthHash(s.capture_id)&&s.freshness.policy_id===r.policy_id&&
    s.freshness.execution_authorized===false&&s.freshness.observed_ms===s.observed_ms&&
    s.observed_ms<=r.analyzed_ms&&r.analyzed_ms-s.observed_ms===s.freshness.capture_age_ms;
  if(![...pairCatalog.map(t=>t.id),'soroban'].every(k=>validSource(r.source_frame.sources[k]))||
     (account?!validSource(r.account.source):r.account!==null))return false;
  if(r.state==='NO_SUPPORTED_BUDGET')return account&&!r.rows.length;
  return ['STALE_SAMPLE','UNCHANGED','COST_NOT_COVERED','INSUFFICIENT_EVIDENCE','REVIEW_REALLOCATION'].includes(r.state)&&
    ['LIMITED','MODERATE'].includes(r.confidence)&&r.cost_model==='SHORTFALL_PROXY_NOT_LP_REVENUE'&&
    r.rows.length===p.portfolio.pairs.length&&r.rows.every((x,i)=>{
      const pair=pairCatalog.find(t=>t.id===p.portfolio.pairs[i]);
      return x.pair_id===pair.id&&sameAsset(x.base,pair.base)&&sameAsset(x.quote,pair.quote)&&
        x.proposed_pct>=0&&x.proposed_pct<=p.portfolio.pair_cap_pct&&
        [x.before_bps,x.after_bps,x.current_pct,x.improvement_bps].every(healthNumber)&&
        x.pools.every(pool=>healthNumber(pool.current_usdc)&&healthNumber(pool.proposed_usdc)&&
          (pool.venue==='native'||p.portfolio.include_aquarius&&pool.venue==='aquarius'));
    })&&r.rows.reduce((n,x)=>n+x.proposed_pct,0)<=100&&r.folds.length<=8&&
      r.folds.every(f=>f.selected_ms<f.test_started_ms&&f.test_started_ms<=f.tested_ms&&f.tested_ms<=r.analyzed_ms)&&
      [r.economics.cost_usdc,r.economics.net_usdc,r.economics.turnover_usdc].every(healthNumber);
}
async function runReview(account,automatic=false){
  if(lab.mode!=='intelligence'||!analysisUI.enabled||lab.running||(!account&&el('lab-run').disabled))return;
  if(account){
    if(!publicReads||el('intel-source').value!=='history')return;
    stopReview();
  }
  const p=reviewParams(),version=lab.version,address=el('intel-address').value.trim();
  lab.result=null;el('lab-result').hidden=true;el('lab-export').disabled=true;
  if(account&&!/^G[A-Z2-7]{55}$/.test(address)){
    put('lab-status','Enter a public Stellar G address.');return;
  }
  if(account){
    if(!p.portfolio.pairs.length){put('lab-status','Select at least one market.');return;}
    p.portfolio.current_pct=Object.fromEntries(p.portfolio.pairs.map(id=>[id,0]));
    p.portfolio.budget_usdc='1';
  }
  lab.running=true;el('lab-run').disabled=el('intel-monitor').disabled=el('intel-wallet').disabled=true;
  put('lab-status',account?'Reading native LP shares…':'Replaying earlier portfolio choices…');
  try{
    const r=await request(account?'/api/intelligence/account':'/api/intelligence',account?{params:p,account_id:address}:p);
    if(version!==lab.version)return;
    if(!validReview(r,p,account))throw Error();
    lab.result=r;analysisUI.publicResult=account;
    drawReview(r);el('lab-result').hidden=false;el('lab-export').disabled=account;
    put('lab-status',stamp(r.source_frame.observed_ms)+' · '+(account?'Public LP estimate · export disabled':
      analysisUI.watch?'Local review active · 5 min':'Saved observations · read only'));
    if(!automatic)el('lab-output-title').scrollIntoView?.({block:'start'});
  }catch{
    if(version===lab.version){
      stopReview();lab.result=null;
      put('lab-status',account?'Public review unavailable. Check the address and local recorder.':
        'Review unavailable. Check inputs and recorded coverage or use the archived sample.');
    }
  }finally{
    lab.running=false;analysisUI.next=Date.now()+300000;
    if(version!==lab.version)invalidateLab();
    else{
      el('lab-run').disabled=false;el('intel-wallet').disabled=!publicReads;
      el('intel-monitor').disabled=p.dataset!=='history';
    }
  }
}
function drawReview(r){
  const chart=el('lab-chart'),summary=el('lab-summary'),detail=el('lab-detail'),proof=el('lab-evidence');
  for(const x of [chart,summary,detail,proof,el('lab-kpis')])x.replaceChildren();
  const verdict={STALE_SAMPLE:'Recording gap · refresh the evidence',UNCHANGED:'No change in modeled allocation',
    COST_NOT_COVERED:'Modeled benefit does not cover costs',INSUFFICIENT_EVIDENCE:'Wait for more adjacent observations',
    REVIEW_REALLOCATION:'Review the proposed allocation',NO_SUPPORTED_BUDGET:'No supported LP budget in range'};
  chart.append(node('h3',verdict[r.state],'lab-gold'));
  if(r.account)chart.append(node('p',r.account.matched+' matched native LP positions · '+r.account.unmatched+
    ' unmatched · Account read '+stamp(r.account.source.observed_ms)+' · Independent market and account clocks. Budget uses matched shares only.'));
  if(!r.rows.length){
    chart.append(node('p','Supported value is 1 to 1 billion USDC equivalent. Wallet balances and Soroban LP holdings are excluded.'));return;
  }
  const e=r.economics,c=r.coverage;
  labKpi('Mean worst shortfall · current → proposed',format(r.before.mean_bps,2)+' → '+format(r.after.mean_bps,2)+' bps');
  labKpi('Targets met · current → proposed',r.before.met+' → '+r.after.met+' of '+r.rows.length);
  chart.append(node('p','Evidence confidence · '+readable(r.confidence)+' · '+r.folds.length+' forward checks · '+c.skipped+' skipped · '+reviewUsdc(r.modeled_budget_usdc)+' budget'),
    node('p','Largest pool weight · '+format(r.current_concentration.largest_budget_pct,2)+'% → '+
      format(r.proposed_concentration.largest_budget_pct,2)+'% · Concentration index (HHI) '+
      [r.current_concentration,r.proposed_concentration].map(a=>a.hhi===null?'—':format(a.hhi,3)).join(' → ')));
  if(r.current_concentration.hhi!==null&&Number(r.proposed_concentration.hhi)>Number(r.current_concentration.hhi)){
    chart.append(node('p','Concentration rises under this allocation. Review pool limits and markets with higher shortfall.','lab-gold'));
  }
  const impact=node('section','','review-impact');
  impact.append(node('h3','Reallocation cost scenario'));
  labTable(impact,['Amount moved','Cost','Impact avoided','After costs','Break-even'],[[
    reviewUsdc(e.turnover_usdc),reviewUsdc(e.cost_usdc),reviewUsdc(e.gross_usdc),reviewUsdc(e.net_usdc),
    e.break_even_rounds==null?'—':e.break_even_rounds+(e.break_even_rounds===1?' round':' rounds')]]);
  impact.append(node('p','One round models a trade in every selected pair. The comparison uses worst-case shortfall as a proxy for user impact. It does not estimate LP income or realized profit.'));
  chart.append(impact);
  const row=r.rows.find(x=>x.pair_id===lab.focus)||r.rows[0];lab.focus=row.pair_id;
  summary.append(node('h3','Review by market'));
  labTable(summary,['Market','Current','Proposed','Δ bps saved','Review flags'],r.rows.map(x=>{
    const btn=node('button',labLabel(x));btn.setAttribute('aria-pressed',String(x===row));
    btn.addEventListener('click',()=>{lab.focus=x.pair_id;drawReview(r);detail.scrollIntoView?.({block:'start'});});
    return [btn,format(x.current_pct,2)+'%',x.proposed_pct+'%',node('span',format(x.improvement_bps,3),
      Number(x.improvement_bps)<0?'lab-red':'lab-green'),x.flags.map(readable).join(' · ')||'—'];
  }));
  detail.append(node('h3',labLabel(row)+' · '+labBps(row.before_bps)+' → '+labBps(row.after_bps)),
    node('p',asset(row.base)+' / '+asset(row.quote)));
  labTable(detail,['Pool','Current USDC','Proposed USDC','Δ bps / 1k'],row.pools.map(x=>[
    labels[x.venue]+' · '+x.id.slice(0,8),format(x.current_usdc),format(x.proposed_usdc),
    x.marginal_bps_per_1000===null?'—':format(x.marginal_bps_per_1000,4)]));
  detail.append(node('p','The last column measures how much worse modeled shortfall would be without that current position per 1,000 USDC deployed. Negative values indicate a modeled disadvantage.'));
  detail.append(node('h3','Walk-forward · one step at a time'),
    node('p',r.params.dataset==='bundle'?'Four irregular archived cohorts. Decisions use only the earlier observation.':
      c.slots+' usable samples · '+c.eligible+' adjacent intervals · up to 8 evenly spaced checks. Gaps are never bridged.'));
  if(r.folds.length){
    labTable(detail,['Selected UTC','Tested UTC','Equal mean','Model mean','Met'],r.folds.map(f=>[
      reviewTime(f.selected_ms),reviewTime(f.tested_ms),labBps(f.equal.mean_bps),labBps(f.optimized.mean_bps),f.optimized.met+' / '+r.rows.length]));
    detail.append(node('p','Each check reselects model weights on the earlier sample, then tests against the next observation. No historical wallet state or realized returns are inferred.'));
  }else detail.append(node('p','No adjacent observations yet.'));
  detail.append(node('h3','Required inventory · unverified'));
  labTable(detail,['Asset','Issuer','Amount'],r.required.map(x=>[x.asset.code,x.asset.issuer||'Native',x.amount]));
  proof.append(node('p','Model assumptions · 5% grid, issuer-specific reserve marks, proportional routing, independent clocks and unknown oracle publication.'));
  for(const key of [row.pair_id,'soroban']){
    const s=r.source_frame.sources[key];
    proof.append(node('p',key+' · '+stamp(s.observed_ms)+' · '+s.ledger_consistency+' · '+s.capture_id));
  }
  for(const x of row.pools)proof.append(node('p',labels[x.venue]+' · '+x.id));
}
