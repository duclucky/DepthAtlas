'use strict';
const decisions={enabled:false,active:false,next:0,hold:false,scan:null,key:null,version:0,riskVersion:0,loading:false};
const dsRow=()=>decisions.scan?.rows.find(r=>r.pair_id===decisions.key);
const dsValue=k=>el('ds-'+k).value.trim();
const dsAmount=x=>x==null?'Unknown':format(x,2);
const dsPct=x=>x==null?'Unknown':format(Math.abs(+x)<.0005?0:x,3)+'%';
function dsParams(){
  return {dataset:dsValue('source'),budget_usdc:dsValue('budget'),trade_usdc:dsValue('trade'),
    target_bps:dsValue('target'),objective:dsValue('objective'),include_aquarius:false};
}
function riskParams(){
  return {dataset:dsValue('source'),pair_id:decisions.key,position_usdc:dsValue('position'),
    cost_usdc:dsValue('cost'),pool_volume_usdc:dsValue('volume')||null};
}
function dsResetRisk(){
  decisions.riskVersion++;
  el('ds-output').replaceChildren();el('ds-output').hidden=true;
  put('ds-risk-status','');el('ds-read').disabled=el('ds-risk').disabled=false;
}
function dsReset(){
  decisions.waiting=false;
  el('rd-view').replaceChildren();
  dsResetRisk();
  el('fd-live').hidden=true;
  el('fd-details').open=false;
  el('fd-plan').replaceChildren();
  decisions.version++;decisions.scan=null;
  el('ds-body').hidden=true;el('ds-export').disabled=true;
  el('ds-public').hidden=!publicReads||dsValue('source')!=='history';
  put('ds-status','Run the scanner to apply these assumptions.');
}
function decisionRoute(page){
  decisions.active=page==='decisions';
  if(!decisions.active){
    dsResetRisk();el('ds-address').value='';
    if(decisions.loading)dsReset();
    return;
  }
  if(!decisions.scan&&!decisions.loading)void runDecisions();
}
async function decisionTick(){
  if(!decisions.active||decisions.loading||document.hidden||decisions.hold||
     (!decisions.scan&&!decisions.waiting)||dsValue('source')!=='history'||Date.now()<decisions.next)return;
  await runDecisions();
}
function holdDecision(){
  decisions.hold=true;
  if(dsValue('source')==='history'&&decisions.scan)
    put('ds-status','Recorded · '+stamp(decisions.scan.frame.observed_ms)+' · Updates paused for review. Run scanner to resume.');
}
function setupDecisions(status){
  radar.setup();
  decisions.enabled=true;
  el('nav-decisions').hidden=false;
  el('ds-source').value=status.recording_available?'history':'bundle';
  for(const k of ['source','budget','trade','target','objective'])on('ds-'+k,'input',dsReset);
  for(const k of ['position','cost','volume','address'])on('ds-'+k,'input',()=>{dsResetRisk();holdDecision();});
  click('ds-run',runDecisions);
  click('fd-demo',()=>{
    if(decisions.loading)return;
    for(const [key,value] of Object.entries({source:'bundle',budget:'100000',trade:'100',target:'100',objective:'capital'}))
      el('ds-'+key).value=value;
    decisions.exit=50;
    el('ds-address').value='';
    return runDecisions();
  });
  click('ds-return',()=>{const list=el('ds-list');list.querySelector?.('button[aria-pressed=true]')?.focus();list.scrollIntoView?.({block:'start'});});
  click('ds-inspect',()=>el('ds-lp').scrollIntoView?.({block:'start'}));
  click('ds-risk',()=>runRisk(false));click('ds-read',()=>runRisk(true));
  click('ds-planner',()=>openDecisionPlan(false));
  click('ds-cap',()=>openDecisionPlan(true));
  for(const mode of ['portfolio','backtest'])click('ds-'+mode,()=>decisionLab(mode));
  click('ds-export',()=>{
    const r=decisions.scan;
    if(!r||!plannerSameTree(r.params,dsParams()))return;
    const a=node('a');
    a.href=URL.createObjectURL(new Blob([JSON.stringify(r,null,2)+'\n'],{type:'application/json'}));
    a.download='depthatlas-scan-'+r.report_id.slice(0,12)+'.json';a.click();
    setTimeout(()=>URL.revokeObjectURL(a.href),1000);
  });
}
function decisionScope(r,p,publicQuery=false){
  const proof=r.frame||r.exit;
  return healthSafe(r)&&healthHash(r.report_id)&&r.network_called===publicQuery&&r.scope==='NATIVE_ONLY'&&
    r.mode===(publicQuery?'PUBLIC_ACCOUNT_SCENARIO':'OFFLINE_SIMULATION')&&
    r.coverage.mode===(p.dataset==='bundle'?'ARCHIVED':'RECORDED')&&r.claim_status==='ASSUMED'&&
    plannerSameTree(p,r.params)&&sameAsset(r.unit,defaultPair.quote)&&
    Number.isSafeInteger(r.analyzed_ms)&&proof.started_ms<=proof.observed_ms&&proof.observed_ms<=r.analyzed_ms&&
    [...pairCatalog.map(x=>x.id),'soroban'].every(k=>{
      const s=proof.sources[k],f=s.freshness;
      return healthHash(s.capture_id)&&f.policy_id===r.policy_id&&f.execution_authorized===false&&
        s.observed_ms===f.observed_ms&&s.observed_ms<=proof.observed_ms&&f.analyzed_ms===r.analyzed_ms&&
        f.capture_age_ms===r.analyzed_ms-s.observed_ms;
    });
}
function validDecision(r,p){
  return decisionScope(r,p)&&r.kind==='OPPORTUNITY_SCAN'&&r.method==='PRIORITY_V1'&&validDrill(r,p)&&radar.valid(r)&&
    r.rows.length===pairCatalog.length&&new Set(r.rows.map(x=>x.pair_id)).size===pairCatalog.length&&
    r.rows.every(x=>{
      const m=pairCatalog.find(y=>y.id===x.pair_id);
      return m&&sameAsset(m.base,x.base)&&sameAsset(m.quote,x.quote)&&healthHash(x.pool_id)&&
        (r.coverage.stalled?x.score===null&&x.priority==='PAUSED':
          Number.isInteger(x.score)&&x.score>=0&&x.score<=100&&['HIGH','MEDIUM','WATCH','TARGET_MET'].includes(x.priority))&&
        x.impact.length===3&&x.impact.every(a=>healthNumber(a.bps)&&healthNumber(a.trade_usdc))&&
        [x.before_bps,x.after_bps,x.benefit_bps,x.best_usdc,x.budget_quote,x.trade_quote].every(healthNumber)&&
        (x.funding==='UNMET'?x.needed_usdc===null:healthNumber(x.needed_usdc)&&+x.needed_usdc<=+p.budget_usdc);
    });
}
async function runDecisions(){
  if(decisions.loading||!decisions.active)return;
  dsReset();const version=decisions.version,p=dsParams();
  decisions.loading=el('ds-run').disabled=true;
  put('ds-status','Checking saved Mainnet evidence and modeling nine markets…');
  try{
    const r=await request('/api/scanner',p);
    if(decisions.version!==version||!plannerSameTree(p,dsParams()))return;
    if(!validDecision(r,p))throw Error();
    decisions.scan=r;decisions.hold=false;decisions.next=Date.now()+300000;
    const stalled=r.coverage.stalled;
    put('ds-status',(p.dataset==='bundle'?'Archived demonstration':'Recorded · up to 24h')+
      ' · '+r.coverage.samples+' reserve samples · '+stamp(r.frame.observed_ms)+
      (stalled?' · Recording gap. Ranking paused.':' · Freshness v2 · Local analysis'+(p.dataset==='history'?' · Updates every 5m':'')));
    const met=r.rows.filter(x=>x.funding==='MET').length,within=r.rows.filter(x=>x.funding==='REACHABLE').length;
    const kpis=el('ds-kpis');kpis.replaceChildren();
    for(const [label,value] of [['First to review',stalled||met===r.rows.length?'—':labLabel(r.rows[0])],
      ['Already on target',met+' / '+r.rows.length],['Reachable with capital',within],['Over budget or unmet',r.rows.length-met-within]]){
      const tile=node('div');tile.append(node('small',label),node('strong',value));kpis.append(tile);
    }
    pickDecision(dsRow()?.pair_id||r.rows[0].pair_id);
    mountDrill(r);
    radar.mount(r);
    el('ds-body').hidden=false;el('ds-export').disabled=false;
  }catch(e){
    if(decisions.version===version){
      dsReset();
      if(p.dataset==='history'&&e.message==='RECORDING_NOT_READY'){
        decisions.waiting=true;decisions.hold=false;decisions.next=Date.now()+60000;
        put('ds-status','Recording incomplete, stale or unavailable. Analysis paused. Retrying in 1 minute.');
        return;
      }
      put('ds-status','Scan unavailable. Check your inputs and local evidence, or select Archived demo.');
    }
  }finally{
    decisions.loading=el('ds-run').disabled=false;
  }
}
function pickDecision(key){
  dsResetRisk();decisions.key=key;
  const r=decisions.scan,x=dsRow(),list=el('ds-list');
  list.replaceChildren();
  for(const row of r.rows){
    const tr=node('tr'),choose=node('button',labLabel(row),'ds-pick');
    choose.setAttribute('aria-controls','ds-detail');
    choose.setAttribute('aria-pressed',String(row===x));
    choose.title=asset(row.base)+' / '+asset(row.quote);
    choose.addEventListener('click',()=>{
      pickDecision(row.pair_id);
      el('ds-detail').focus?.({preventScroll:true});
      el('ds-detail').scrollIntoView?.({block:'nearest'});
    });
    const badge=node('span',row.score??'—','ds-score '+row.priority);
    if(row.score!=null){
      const rail=node('span'),fill=node('span');
      fill.style.width=row.score+'%';rail.append(fill);badge.append(rail);
    }
    tr.className=row===x?'ds-selected':'';
    const need=row.needed_usdc==null?'Unmet':+row.needed_usdc===0?'On target':'$'+dsAmount(row.needed_usdc);
    const captions=['Market','Priority','Worst · bps','Gain / 1k · bps','Capital · USDC'];
    for(const [i,value] of [choose,badge,format(row.before_bps),format(row.benefit_bps,3),need].entries()){
      const td=node('td');td.setAttribute('data-label',captions[i]);if(typeof value==='string')td.textContent=value;else td.append(value);tr.append(td);
    }
    list.append(tr);
  }
  put('ds-name',labLabel(x));put('ds-lp-name',labLabel(x)+' · LP performance & risk');
  put('ds-priority',readable(x.priority));el('ds-priority').className='ds-badge '+x.priority;
  put('ds-transfer','');el('ds-cap').hidden=true;
  const detail=el('ds-case'),proof=el('ds-proof');
  const evidence=r.frame.sources[key];
  const outcome=node('div','','ds-outcome');
  outcome.append(node('small','Worst shortfall · before → after'),
    node('strong',format(x.before_bps)+' → '+format(x.after_bps)+' bps'),
    node('p',x.funding==='MET'?'Target met at current reserves.':
      (x.funding==='UNMET'?'Best tested · ':'First passing step · ')+dsAmount(x.best_usdc)+' USDC added.'));
  detail.replaceChildren(outcome,node('small','Trading cost at current reserves · fees included'));
  const bands=node('div','','ds-bands');
  for(const point of x.impact){
    const b=node('div');b.append(node('small','$'+dsAmount(point.trade_usdc)),node('b',format(point.bps)+' bps'));bands.append(b);
  }
  const metrics=node('dl');
  line(metrics,'Pair volume · USDC value',dsAmount(x.volume_usdc)+' · '+x.bars+'/288 bars');
  line(metrics,'5m RMS move / max depth loss',dsPct(x.rms_pct)+' / '+dsPct(x.depth_loss_pct));
  line(metrics,'Largest sampled venue',x.top_venue?labels[x.top_venue]+' · '+dsPct(x.top_pct):'Unknown');
  line(metrics,'Evidence confidence',readable(x.confidence)+(x.coverage.length?' · coverage gaps':''));
  detail.append(bands,metrics);
  proof.replaceChildren(node('p','Priority weights · gap 35, gain 25, demand 15, volatility 5, depth loss 10, concentration 10. Missing inputs add no points. Targets met sort last.'));
  const factors=node('dl');
  for(const [name,value] of Object.entries(x.factors))line(factors,readable(name),dsAmount(value));
  proof.append(factors,node('p','RMS source · '+readable(x.move_source)+' · '+x.changes+' adjacent changes'),node('p','Volume covers observed 5m pair bars. Unknown intervals are excluded.'),
    node('p',x.bars?stamp(x.first_bar_ms)+' — '+stamp(x.last_bar_ms)+' · bar starts':'No observed volume bars'),
    node('p',asset(x.base)+' / '+asset(x.quote)),
    node('p','Native pool · '+x.pool_id),node('p','Ledger observations · '+evidence.freshness.observed_ledgers.join(', ')),
    node('p','Capture · '+evidence.capture_id),node('p','Activity digest · '+x.evidence_id),
    node('p','Third-party pool. Read-only research. Oracle publication unknown.'));
}
function decisionLab(mode){
  const x=dsRow();if(!x||lab.running)return;
  const p=decisions.scan.params;
  for(const [name,value] of Object.entries({budget:p.budget_usdc,trade:p.trade_usdc,target:p.target_bps,objective:p.objective,source:'bundle'}))
    el('lab-'+name).value=value;
  el('lab-aqua').checked=false;
  const entry=lab.weights.get(x.pair_id);
  entry.include.checked=true;entry.weight.disabled=false;
  lab.focus=x.pair_id;labMode(mode);
  window.location.hash='#strategy';route();
  put('lab-status',labLabel(x)+' selected · saved Strategy cohorts. '+(mode==='portfolio'?'The budget is now shared across selected pairs.':'Per-pair budget retained.'));
}
async function openDecisionPlan(capped){
  const x=dsRow();if(!x)return;
  if(busy.size||demoLoading||plannerBusy){
    put('ds-transfer','Planner is busy. Please retry after the current analysis.');return;
  }
  if(+x.trade_quote>1e9||+x.trade_quote<=0){
    put('ds-transfer','Change the trade size. The converted amount is outside Planner limits.');return;
  }
  if(+x.budget_quote>1e9&&(!capped||el('ds-cap').hidden)){
    holdDecision();
    put('ds-transfer','Converted budget exceeds the Planner limit of 1,000,000,000 '+x.quote.code+'. Change the budget or apply the limit in Planner only.');
    el('ds-cap').hidden=false;return;
  }
  const p=decisions.scan.params;
  automatic=false;savedMode=true;
  const same=selectedPair.id===x.pair_id;
  if(!same)choosePair(x.pair_id,false);
  el('planner-aqua').checked=false;el('planner-objective').value=p.objective;
  el('planner-budget').value=capped?'1000000000':x.budget_quote;el('planner-trade').value=x.trade_quote;
  el('planner-limit').value=p.target_bps;
  manualReference=false;describeObjective();
  window.location.hash='#planner';route();
  await useSaved();
  if(selectedPair.id===x.pair_id&&window.location.hash==='#planner')
    invalidatePlanner((capped?'Capped budget. ':'')+'Scanner inputs converted to '+x.quote.code+'. Check the Planner’s own saved reserves, reference and token balances.',true);
}

function validRisk(r,p,account){
  const x=dsRow();
  if(!decisionScope(r,p,account)||r.kind!=='LP_RISK'||r.pair_id!==x.pair_id||!sameAsset(x.base,r.base)||
    !sameAsset(x.quote,r.quote)||r.pool_id!==x.pool_id||r.earned_fees_usdc!==null||
    (account?!r.account?.async_clocks:r.account!==null))return false;
  if(r.state==='NO_MATCHED_POSITION')return account&&r.stress.length===0;
  return ['SCENARIO','STALE_SAMPLE'].includes(r.state)&&r.stress.length===8&&
    (r.entry?r.entry.observed_ms<r.exit.started_ms&&healthNumber(r.comparison.delta_usdc):r.comparison===null)&&
    (p.pool_volume_usdc==null?r.scenario_fees_usdc===null:healthNumber(r.scenario_fees_usdc))&&
    r.stress.every((s,i)=>s.shock_pct===[-30,-20,-10,-5,5,10,20,30][i]&&
      [s.il_pct,s.lp_usdc,s.hold_usdc,s.required_fees_usdc].every(healthNumber)&&
      (s.break_even_volume_usdc===null||healthNumber(s.break_even_volume_usdc))&&
      (p.pool_volume_usdc==null?s.net_vs_hold_usdc===null:healthNumber(s.net_vs_hold_usdc)));
}
async function runRisk(account){
  if(!dsRow()||!decisions.active)return;
  dsResetRisk();holdDecision();
  const p=riskParams(),version=decisions.riskVersion,address=dsValue('address');
  if(account&&(!publicReads||p.dataset!=='history'||!/^G[A-Z2-7]{55}$/.test(address))){
    put('ds-risk-status','Use recorded history and a public Stellar G address.');return;
  }
  el('ds-risk').disabled=el('ds-read').disabled=true;
  put('ds-risk-status','Checking native pool shares and price scenarios…');
  try{
    const r=await request(account?'/api/lp-risk/account':'/api/lp-risk',account?{params:p,account_id:address}:p);
    if(version!==decisions.riskVersion||!plannerSameTree(p,riskParams())||account&&address!==dsValue('address'))return;
    if(!validRisk(r,p,account))throw Error();
    if(r.state==='NO_MATCHED_POSITION'){
      put('ds-risk-status','No positive LP shares for this exact native pool.');return;
    }
    const root=el('ds-output'),c=r.comparison;
    put('ds-risk-status',(r.coverage.stalled?'Recording gap · historical only · ':'')+stamp(r.exit.observed_ms)+
      (account?' · Public shares at ledger '+r.account.ledger+' · pool and account times differ':' · Assumed contribution')+
      (r.exit.observed_ms!==decisions.scan.frame.observed_ms?' · New sample since scan':''));
    const metrics=node('div','','ds-kpis');
    for(const [label,value] of [['Position · USDC',dsAmount(r.position_usdc)],['Pool share',format(r.fraction_pct,6)+'%'],
      ['Earned fees','Unknown'],['Modeled fees · USDC',dsAmount(r.scenario_fees_usdc)]]){
      const tile=node('div');tile.append(node('small',label),node('strong',value));metrics.append(tile);
    }
    root.append(metrics,node('p',r.base_quantity+' '+r.base.code+' + '+r.quote_quantity+' '+r.quote.code+
      ' · '+format(r.fee_bps,0)+' bps pool fee · constant share and assumed pool turnover. Pair volume is excluded.'));
    if(+r.fraction_pct>=50)root.append(node('p','Concentration warning · this position represents at least half the pool. Turnover and future pricing are uncertain.','ds-warning'));
    root.append(node('h3','LP share vs holding'));
    if(c){
      root.append(node('p',stamp(r.entry.observed_ms)+' → '+stamp(r.exit.observed_ms)+
        ' · Same starting value as the position above. Historical comparison only, independent of actual deposit timing and modeled costs.'));
      labTable(root,['LP value · USDC','Hold · USDC','Difference · USDC','LP vs hold','Fee-free IL','Invariant / share Δ'],
        [[dsAmount(c.observed_share_value_usdc),dsAmount(c.hold_usdc),dsAmount(c.delta_usdc),dsPct(c.vs_hold_pct),
          dsPct(c.il_pct),labBps(c.invariant_per_share_change_bps)]]);
    }else root.append(node('p','Two distinct samples with advancing ledgers are needed for a comparison.'));
    root.append(node('h3','Price stress · USDC value'),
      node('p','Quote value held constant. Break-even turnover covers impermanent loss and the assumed cost. Enter pool turnover to see net impact vs holding.'));
    labTable(root,['Base move','Hold','LP before fees','IL','Fees needed','Break-even turnover','Net vs hold'],
      r.stress.map(s=>[(s.shock_pct>0?'+':'')+s.shock_pct+'%',dsAmount(s.hold_usdc),dsAmount(s.lp_usdc),dsPct(s.il_pct),
        dsAmount(s.required_fees_usdc),dsAmount(s.break_even_volume_usdc),dsAmount(s.net_vs_hold_usdc)]));
    root.append(node('p','Research scenario · limited confidence · no guarantee of earnings. Pool '+r.pool_id));
    root.hidden=false;root.scrollIntoView?.({block:'nearest'});
  }catch{
    if(version===decisions.riskVersion){
      el('ds-output').hidden=true;
      put('ds-risk-status','Analysis unavailable. Check amounts, the selected evidence and any public address.');
    }
  }finally{
    if(version===decisions.riskVersion)el('ds-risk').disabled=el('ds-read').disabled=false;
  }
}

// All budgets are evaluated on one immutable scan. Use stroops for budget checks.
const fdExits=[0,10,25,50,75,90];
function fdUnits(x){
  if(typeof x!=='string'||!/^\d{1,24}(?:\.\d{1,7})?$/.test(x))throw Error('Invalid fixed point');
  const [i,f='']=x.split('.');
  return BigInt(i+f.padEnd(7,'0'));
}
function validDrill(r,p){
  const d=r.fire_drill;
  if(!d||d.method!=='NATIVE_EXIT_V1'||d.slices!==90||+d.budget_usdc!==+p.budget_usdc||
     !plannerSameTree(d.price_pct,p.objective==='robust'?[0,-20,20]:[0])||!Array.isArray(d.cases))return false;
  if(r.coverage.stalled)return d.state==='PAUSED'&&!d.cases.length&&d.replay===null;
  if(d.replay!==null){
    const a=d.replay;
    if(!decisionScope({...r,frame:a.entry},p)||a.entry.observed_ms>=r.frame.started_ms||
       a.cases.length!==fdExits.length||!a.cases.every((c,i)=>
         c.exit_pct===fdExits[i]&&c.rows.length===9&&new Set(c.rows.map(x=>x.pair_id)).size===9&&
         c.rows.every(x=>r.rows.some(y=>y.pair_id===x.pair_id)&&Number.isInteger(x.units)&&x.units>=0&&
           healthNumber(x.later_bps)&&healthNumber(x.equal_bps)&&
           x.met===(+x.later_bps<=+p.target_bps)&&x.equal_met===(+x.equal_bps<=+p.target_bps))&&
         c.rows.reduce((n,x)=>n+x.units,0)<=90&&Number.isInteger(c.entry_covered)&&c.entry_covered>=0&&c.entry_covered<=9&&
         c.rows.filter(x=>x.met).length===c.covered&&c.rows.filter(x=>x.equal_met).length===c.equal))return false;
  }
  const cap=fdUnits(d.budget_usdc);
  return d.state==='MODELED'&&d.cases.length===fdExits.length&&d.cases.every((c,i)=>{
    if(c.exit_pct!==fdExits[i]||c.rows.length!==9||new Set(c.rows.map(x=>x.pair_id)).size!==9)return false;
    let units=0,spent=0n,before=0,equal=0,covered=0;
    for(const x of c.rows){
      const market=r.rows.find(y=>y.pair_id===x.pair_id);
      if(!market||x.pool_id!==market.pool_id||
         ![x.before_bps,x.after_bps,x.equal_bps].every(n=>healthNumber(n)&&+n>=0&&+n<=10000))return false;
      const need=x.required_units,n=x.units;
      if(need!==null&&(!Number.isInteger(need)||need<0||need>90))return false;
      const cost=fdUnits(x.spent_usdc),a=fdUnits(x.base),b=fdUnits(x.quote);
      if(!Number.isInteger(n)||n<0||n>90||cost*90n>cap*BigInt(n))return false;
      if(n===0?(cost+a+b!==0n||x.before_bps!==x.after_bps):(n!==need||a===0n||b===0n))return false;
      if(x.state!==(need===0?'INTACT':need===null?'UNMET':n?'RESTORED':'DEFERRED'))return false;
      const met=+x.before_bps<=+p.target_bps,ok=+x.after_bps<=+p.target_bps;
      if(met!==(need===0)||ok!==(met||n>0))return false;
      before+=Number(met);covered+=Number(ok);equal+=Number(+x.equal_bps<=+p.target_bps);
      spent+=cost;units+=n;
    }
    const actual=fdUnits(c.spent_usdc),left=fdUnits(c.remaining_usdc);
    return c.before===before&&c.equal===equal&&c.covered===covered&&covered>=equal&&
      c.units===units&&units<=90&&spent<=actual&&actual-spent<9n&&
      actual+left<=cap&&cap-actual-left<=1n;
  });
}
function mountDrill(r){
  const d=r.fire_drill;
  el('fd-live').hidden=d.state==='PAUSED';
  if(d.state==='PAUSED'){
    put('fd-caption','Recording gap · allocation paused until a current cohort is available.');
    return;
  }
  put('fd-caption','If liquidity leaves, how many markets stay within '+format(r.params.target_bps)+' bps on a $'+
    dsAmount(r.params.trade_usdc)+' trade? Split $'+dsAmount(d.budget_usdc)+' across nine pools. '+
    (d.price_pct.length===3?'Both directions at unchanged and ±20% prices.':'Both directions at unchanged prices.'));
  const group=el('fd-exits');
  group.replaceChildren();
  for(const c of d.cases){
    const b=node('button',c.exit_pct+'% exit');
    b.addEventListener('click',()=>{
      if(decisions.scan!==r)return;
      decisions.exit=c.exit_pct;
      holdDecision();paintDrill(r);
    });
    group.append(b);
  }
  paintDrill(r);
}
function paintDrill(r){
  const c=r.fire_drill.cases.find(v=>v.exit_pct===(decisions.exit??50));
  Array.from(el('fd-exits').children).forEach((b,i)=>b.setAttribute('aria-pressed',String(fdExits[i]===c.exit_pct)));
  const bars=el('fd-bars');
  bars.replaceChildren();
  for(const [label,count,style] of [['No action',c.before,'plain'],['Equal split',c.equal,'even'],['Targeted',c.covered,'target']]){
    const row=node('div','',style),track=node('div');
    for(let i=0;i<9;i++)track.append(node('i','',i<count?'filled':''));
    row.append(node('span',label),track,node('b',count+' / 9'));bars.append(row);
  }
  const delta=c.covered-c.equal;
  put('fd-label',c.exit_pct+'% exit · vs equal split');
  put('fd-delta',delta?'+'+delta+' market'+(delta===1?'':'s')+' on target':'Same coverage');
  const replay=r.fire_drill.replay,trial=replay?.cases.find(v=>v.exit_pct===c.exit_pct);
  put('fd-replay',trial?'Earlier plan · '+stamp(replay.entry.observed_ms)+' → '+stamp(r.frame.observed_ms)+
    ' · Same shock, no new capital. Targeted coverage '+trial.entry_covered+' → '+trial.covered+
    ' of 9. Equal split at the later snapshot: '+trial.equal+' of 9.':
    'Earlier plan unavailable. Two comparable reserve snapshots are required.');
  const rescued=c.rows.filter(x=>x.state==='RESTORED').map(x=>labLabel(r.rows.find(y=>y.pair_id===x.pair_id)));
  put('fd-summary',(rescued.length?'Restore '+rescued.join(', ')+'. ':c.covered===9?'All markets already pass. ':'No extra market reaches the target. ')+
    '$'+dsAmount(c.spent_usdc)+' used · $'+dsAmount(c.remaining_usdc)+' left.');
  const plan=el('fd-plan');plan.replaceChildren();
  const rank={RESTORED:0,DEFERRED:1,INTACT:2,UNMET:3};
  for(const x of [...c.rows].sort((a,b)=>rank[a.state]-rank[b.state])){
    const m=r.rows.find(y=>y.pair_id===x.pair_id),line=node('div','','fd-row '+x.state);
    const name=node('b',labLabel(m));name.title=asset(m.base)+' / '+asset(m.quote);
    const allocation=node('div');
    allocation.append(node('b','$'+dsAmount(x.spent_usdc)));
    if(x.units)allocation.append(node('small',x.base+' '+m.base.code+' + '+x.quote+' '+m.quote.code));
    const costs=node('div');
    costs.append(node('b',format(x.before_bps)+' → '+format(x.after_bps)+' bps'),node('small','Equal split · '+format(x.equal_bps)+' bps'));
    line.append(name,node('span',readable(x.state)),costs,allocation);
    plan.append(line);
  }
}
