'use strict';
const lab={enabled:false,mode:'backtest',version:0,weights:new Map(),running:false,result:null,focus:'xlm-usdc'};
const labPortfolio=()=>lab.mode==='portfolio'||lab.mode==='intelligence';
const labNames={manual:'Manual',equal:'Equal split',quotehive:'DepthAtlas'};
const labBps=x=>format(x,3)+' bps';
const labLabel=r=>r.base.code+' / '+r.quote.code+(r.pair_id==='usdc-usdc'?' *':'');
const labInteger=id=>el(id).value.trim()===''?null:Number(el(id).value);
function labParams(){
  const p={budget_usdc:el('lab-budget').value.trim(),trade_usdc:el('lab-trade').value.trim(),
    target_bps:el('lab-target').value.trim(),objective:el('lab-objective').value,include_aquarius:el('lab-aqua').checked};
  if(!labPortfolio())return {...p,native_pct:labInteger('lab-native')};
  const pairs=[],current_pct={};
  for(const [id,{include,weight}] of lab.weights)if(include.checked){
    pairs.push(id);current_pct[id]=weight.value.trim()===''?null:Number(weight.value);
  }
  return {...p,pairs,current_pct,source:el('lab-source').value,pair_cap_pct:labInteger('lab-pair-cap'),
    pool_cap_pct:labInteger('lab-pool-cap'),drift_pct:labInteger('lab-drift')};
}
function invalidateLab(){
  lab.version++;lab.result=null;
  if(lab.mode==='intelligence')resetReview();
  el('lab-result').hidden=true;el('lab-export').disabled=true;
  let valid=true;
  if(labPortfolio()){
    const p=labParams(),values=Object.values(p.current_pct),sum=values.reduce((x,y)=>x+y,0);
    valid=p.pairs.length>0&&sum<=100&&values.every(x=>Number.isInteger(x)&&x>=0);
    put('lab-total',valid?p.pairs.length+' markets · '+sum+'% assigned now · '+(100-sum)+'% idle':
      'Choose markets and enter whole percentages totaling at most 100%.');
  }
  el('lab-run').disabled=!valid||lab.running;
  put('lab-status',valid?'Local simulation · no network reads':'Check the current weights.');
}
function labMode(mode){
  lab.mode=mode;
  const pf=labPortfolio();
  select('lab-',['backtest','portfolio','intelligence','timeline'],mode);
  switchReview(mode);
  el('lab-constraints').hidden=!pf;el('lab-manual').hidden=pf;
  put('lab-config',pf?'Portfolio limits':'Test assumptions');
  put('lab-output-title',pf?'Capital allocation':'Strategy comparison');
  put('lab-budget-label',pf?'Total budget · USDC value':'Budget per pair · USDC value');
  put('lab-run',pf?'Optimize portfolio':'Run backtest');
  put('lab-guide',pf?'Allocate one shared budget in 5% steps. Save capital minimizes squared target misses, then assigned capital. Robust minimizes squared stress shortfalls. Each selected market has equal priority.':
    'Each pair gets its own budget. Compare three strategies chosen at the first observation and held through three later samples. Lower shortfall is better. Select a pair to inspect the results.');
  if(mode==='intelligence'){
    put('lab-config','Portfolio review');
    put('lab-run','Review manual allocation');
    put('lab-output-title','Portfolio intelligence');
    put('lab-guide','Compare a hypothetical current allocation with a new model. Enter pair weights below. Trading impact is a scenario estimate. It is not LP income.');
  }
  invalidateLab();
}
function setupLab(){
  lab.enabled=true;el('nav-strategy').hidden=false;
  for(const p of pairCatalog){
    const row=node('div'),label=node('label'),include=node('input'),weight=node('input');
    include.type='checkbox';include.checked=true;
    weight.type='number';weight.min='0';weight.max='100';weight.value='0';
    weight.setAttribute('aria-label',p.id+' current weight in percent');
    label.append(include,node('span',labLabel({...p,pair_id:p.id})));
    label.title=asset(p.base)+' / '+asset(p.quote);
    row.append(label,weight,node('span','%'));el('lab-weights').append(row);
    lab.weights.set(p.id,{include,weight});
    include.addEventListener('change',()=>{weight.disabled=!include.checked;invalidateLab();});
    weight.addEventListener('input',invalidateLab);
  }
  for(const id of ['objective','budget','trade','target','aqua','native','source','pair-cap','pool-cap','drift']){
    on('lab-'+id,'input',invalidateLab);
    on('lab-'+id,'change',invalidateLab);
  }
  click('lab-portfolio',()=>labMode('portfolio'));
  click('lab-backtest',()=>labMode('backtest'));
  click('lab-run',()=>lab.mode==='intelligence'?runReview(false):runLab());
  click('lab-export',()=>{
    if(lab.mode==='intelligence')return downloadReview();
    if(!lab.result||lab.running||!plannerSameTree(lab.result.params,labParams()))return;
    const url=URL.createObjectURL(new Blob([JSON.stringify(lab.result,null,2)+'\n'],{type:'application/json'}));
    const a=node('a');a.href=url;a.download='depthatlas-'+lab.mode+'-'+lab.result.report_id.slice(0,12)+'.json';
    a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);
  });
  labMode('backtest');
}
function validLab(r,p){
  const pf=labPortfolio(),ids=pf?p.pairs:pairCatalog.map(x=>x.id);
  const frames=pf?[r.source_frame]:r.frames;
  const source=s=>healthHash(s.capture_id)&&s.freshness.policy_id===r.policy_id&&s.freshness.execution_authorized===false&&
    s.freshness.observed_ms===s.observed_ms&&s.freshness.analyzed_ms===r.analyzed_ms&&
    s.observed_ms<=r.analyzed_ms&&s.freshness.capture_age_ms===r.analyzed_ms-s.observed_ms;
  const pools=items=>items.length>0&&items.every(a=>healthNumber(a.usdc)&&+a.usdc>=0&&
    (a.venue==='native'||p.include_aquarius&&a.venue==='aquarius')&&healthNumber(a.base)&&healthNumber(a.quote));
  return healthSafe(r)&&r.kind===(pf?'PORTFOLIO_OPTIMIZER':'STRATEGY_BACKTEST')&&r.mode==='OFFLINE_SIMULATION'&&
    r.claim_status==='ASSUMED'&&r.network_called===false&&healthHash(r.report_id)&&r.version===1&&
    sameAsset(r.unit,defaultPair.quote)&&plannerSameTree(r.params,p)&&r.rows.length===ids.length&&
    frames.length===(pf?1:4)&&frames.every((f,i)=>f.started_ms<=f.observed_ms&&(!i||frames[i-1].observed_ms<f.started_ms)&&
      [...pairCatalog.map(x=>x.id),'soroban'].every(k=>source(f.sources[k])&&f.sources[k].observed_ms<=f.observed_ms))&&
    (!pf||r.assigned_pct<=100&&r.rows.reduce((s,x)=>s+x.budget_pct,0)===r.assigned_pct&&
      healthNumber(r.spent_usdc)&&+r.spent_usdc<=+p.budget_usdc&&r.funding_status==='INVENTORY_UNVERIFIED')&&
    r.rows.every((x,i)=>{
      const pair=pairCatalog.find(m=>m.id===ids[i]);
      if(x.pair_id!==pair.id||!sameAsset(x.base,pair.base)||!sameAsset(x.quote,pair.quote))return false;
      if(pf)return pools(x.pools)&&healthNumber(x.worst_bps)&&x.budget_pct<=p.pair_cap_pct&&
        x.pools.every(a=>a.budget_pct>=0&&a.budget_pct%5===0&&a.budget_pct<=p.pool_cap_pct)&&
        x.pools.reduce((s,a)=>s+a.budget_pct,0)===x.budget_pct;
      return r.selection_frame===0&&r.held_out===3&&source(x.price_history.source)&&x.lp_fees_usdc===null&&
        x.strategies.length===3&&x.strategies.every((s,j)=>s.strategy===Object.keys(labNames)[j]&&
          pools(s.allocations)&&healthNumber(s.spent_usdc)&&+s.spent_usdc<=+p.budget_usdc&&s.points.length===4&&
          s.points.every((point,k)=>point.frame===k&&healthNumber(point.worst_bps)));
    });
}
async function runLab(){
  if(!lab.enabled||lab.running||el('lab-run').disabled)return;
  const p=labParams(),version=lab.version;
  lab.running=true;lab.result=null;el('lab-result').hidden=true;el('lab-export').disabled=el('lab-run').disabled=true;
  put('lab-status','Validating saved sources and testing allocations…');
  try{
    const r=await request('/api/'+lab.mode,p);
    if(version!==lab.version||!plannerSameTree(p,labParams()))return;
    if(!validLab(r,p))throw Error();
    lab.result=r;drawLab();el('lab-result').hidden=false;el('lab-export').disabled=false;
    el('lab-output-title').scrollIntoView?.({block:'start'});
    put('lab-status','Saved Mainnet · '+stamp((labPortfolio()?r.source_frame:r.frames.at(-1)).observed_ms)+' · Freshness v2');
  }catch{
    if(version===lab.version){
      lab.result=null;el('lab-result').hidden=true;el('lab-export').disabled=true;
      put('lab-status',p.source==='cache'?'No usable complete newer sample or invalid inputs. Check limits and run a full Health scan.':
        'Analysis unavailable. Check the local evidence, limits, budget and trade size (at least 1).');
    }
  }finally{
    lab.running=false;
    if(version!==lab.version)invalidateLab();
    else el('lab-run').disabled=false;
  }
}
function labTable(root,head,rows){
  const wrap=node('div','','table-wrap'),table=node('table'),tr=node('tr'),thead=node('thead'),body=node('tbody');
  tr.append(...head.map(t=>node('th',t)));thead.append(tr);
  for(const values of rows){
    const row=node('tr');
    for(const [column,v] of values.entries()){
      const cell=node('td');cell.setAttribute('data-label',head[column]);
      if(v&&typeof v==='object')cell.append(v);else cell.textContent=v??'—';
      row.append(cell);
    }
    body.append(row);
  }
  table.append(thead,body);wrap.append(table);root.append(wrap);
}
function labKpi(label,value){
  const card=node('div');card.append(node('small',label),node('strong',value));el('lab-kpis').append(card);
}
function labPick(r){
  const button=node('button',labLabel(r));
  button.title=asset(r.base)+' / '+asset(r.quote);
  button.setAttribute('aria-pressed',String(lab.focus===r.pair_id));
  button.addEventListener('click',()=>{
    lab.focus=r.pair_id;drawLab();
    el(labPortfolio()?'lab-detail':'lab-chart').scrollIntoView?.({block:'start'});
  });
  return button;
}
function labPlot(root,lines,times,label){
  const svg=svgPart('svg',{viewBox:'0 0 660 192',role:'img','aria-label':label});
  const values=lines.flatMap(l=>l.values.map(Number)),high=Math.max(...values),low=Math.min(...values);
  const x=i=>85+552*(times[i]-times[0])/(times.at(-1)-times[0]||1);
  const y=v=>high===low?82:146-123*(Number(v)-low)/(high-low);
  for(const v of high===low?[high]:[high,(high+low)/2,low]){
    svg.append(svgPart('line',{x1:82,x2:642,y1:y(v),y2:y(v),stroke:'var(--line)'}));
    const tag=svgPart('text',{x:76,y:y(v)+4,'text-anchor':'end'});tag.textContent=format(v,3);svg.append(tag);
  }
  for(const [i,align] of [[0,'start'],[times.length-1,'end']]){
    const tag=svgPart('text',{x:x(i),y:179,'text-anchor':align});tag.textContent=stamp(times[i]);svg.append(tag);
  }
  const legend=node('div','','lab-legend');
  for(const l of lines){
    const key=node('span',l.name,'lab-'+l.color);
    legend.append(key);
    const color='var(--'+l.color+')';
    for(let i=0;i<times.length;i++){
      if(i&&!(times.length>4&&times[i]-times[i-1]>3600000))
        svg.append(svgPart('line',{x1:x(i-1),x2:x(i),y1:y(l.values[i-1]),y2:y(l.values[i]),stroke:color}));
      const dot=svgPart('circle',{cx:x(i),cy:y(l.values[i]),r:times.length>4?1.8:4,fill:color,stroke:'none'});
      const tip=svgPart('title',{});tip.textContent=l.name+' · '+stamp(times[i])+' · '+l.values[i];dot.append(tip);svg.append(dot);
    }
  }
  root.append(node('h3',label),legend,svg);
}

function labBacktest(r,row,chart,summary,detail){
  const best=row.strategies[2],history=row.price_history;
  labKpi('DepthAtlas · entry capital',format(best.spent_usdc)+' USDC');
  labKpi('Target met after selection',best.later_hits+' / '+r.held_out+' samples');
  labPlot(chart,row.strategies.map((s,i)=>({name:labNames[s.strategy],color:['dim','green','gold'][i],
    values:s.points.map(q=>q.worst_bps)})),r.frames.map(f=>f.observed_ms),labLabel(row)+' · worst shortfall (bps)');
  summary.append(node('h3','Worst later shortfall · bps'));
  labTable(summary,['Pair','Manual','Equal','DepthAtlas','DA capital','Hits'],r.rows.map(x=>[
    labPick(x),...x.strategies.map(s=>format(s.worst_later_bps,3)),format(x.strategies[2].spent_usdc),
    x.strategies[2].later_hits+' / '+r.held_out]));
  detail.append(node('h3',labLabel(row)+' · impact versus no addition'));
  labTable(detail,['Strategy','USDC used','Mean Δ bps','Δ per 1k','LP vs hold¹'],row.strategies.map(s=>[
    labNames[s.strategy],format(s.spent_usdc),format(s.mean_saving_bps,4),
    s.bps_per_1000_usdc===null?'—':format(s.bps_per_1000_usdc,4),
    s.points.at(-1).lp_vs_hold_pct===null?'—':format(s.points.at(-1).lp_vs_hold_pct,6)+'%']));
  detail.append(node('p','Positive Δ means lower shortfall over the later observations. ¹ Final modeled position relative to holding the deposited tokens, before fees. Idle capital is excluded.'));
  labTable(detail,['Sample UTC','No add','Manual','Equal','DA worst²','DA spot'],r.frames.map((f,i)=>[
    stamp(f.observed_ms).slice(11,16)+(i?'':' · entry'),format(row.no_addition_bps[i],3),
    ...row.strategies.map(s=>format(s.points[i].worst_bps,3)),format(best.points[i].spot_bps,3)]));
  detail.append(node('p','² Worst required scenario in bps. LP fees received are unknown. The invariant per native pool share changed by '+
    (row.native_invariant_growth_bps.at(-1)===null?'an unknown amount':labBps(row.native_invariant_growth_bps.at(-1)))+'.'));
  labTable(detail,['Eligible pool','Manual','Equal','DepthAtlas'],best.allocations.map((a,i)=>[
    labels[a.venue]+' · '+a.id.slice(0,8),...row.strategies.map(s=>format(s.allocations[i].usdc))]));
  labPlot(detail,[{name:'Fee-free constant product',color:'gold',values:history.series.map(x=>x.il_pct)}],
    history.series.map(x=>x.time),'Price history · impermanent loss (%)');
  detail.append(node('p',history.series.length+' / 168 hourly observations · '+history.missing_hours+' gaps · worst '+
    format(history.worst_il_pct,5)+'%. This separate illustration uses trade averages relative to the first observed hour. No missing prices are filled.'));
}
function labPortfolioView(r,row,chart,summary,detail){
  labKpi('Assigned · '+r.assigned_pct+'% of budget',format(r.spent_usdc)+' USDC');
  labKpi('Idle · '+r.optimized.met+' of '+r.rows.length+' targets met',format(r.idle_usdc)+' USDC');
  const strip=node('div','','lab-strip');
  const svg=svgPart('svg',{viewBox:'0 0 600 22','aria-label':'Budget allocation by market and unassigned capital',role:'img'});
  let left=0;
  const legend=node('div','','lab-legend');
  const colors=['#6b9af7','#58c9ac','#f0b445','#ed758a','#b28cf2','#51b8de','#93b85a','#df9766','#a9aab3'];
  for(const [i,x] of r.rows.entries()){
    if(!x.budget_pct)continue;
    const block=svgPart('rect',{x:left*6,y:0,width:6*x.budget_pct,height:22,fill:colors[i],stroke:'var(--bg)'});
    const tip=svgPart('title',{});tip.textContent=labLabel(x)+' · '+x.budget_pct+'%';block.append(tip);svg.append(block);
    const name=node('span'),dot=svgPart('svg',{viewBox:'0 0 12 12'});
    dot.append(svgPart('circle',{cx:6,cy:6,r:5,fill:colors[i],stroke:'none'}));
    name.append(dot,node('span',tip.textContent));legend.append(name);left+=x.budget_pct;
  }
  if(left<100)legend.append(node('span','Idle · '+(100-left)+'%'));
  strip.append(svg);chart.append(strip,legend);
  labTable(summary,['Allocation','USDC used','Mean bps','RMS bps','Worst bps','Met'],[
    ['No addition','0',r.before],['Equal split',format(r.equal_usdc),r.equal],['DepthAtlas',format(r.spent_usdc),r.optimized]
  ].map(([name,spend,x])=>[name,spend,format(x.mean_bps,2),format(x.rms_bps,2),format(x.worst_bps,2),x.met+' / '+r.rows.length]));
  summary.append(node('p',r.state==='ALL_TARGETS_MET'?'All modeled targets met.':
    'Some targets remain unmet. A market may fare worse than under equal allocation. Review flags compare model weights with your inputs.'));
  labTable(summary,['Pair','Current','Model','USDC','Δ pp','Shortfall','Review'],r.rows.map(x=>[
    labPick(x),x.current_pct+'%',x.budget_pct+'%',format(x.spent_usdc),(x.delta_pct>0?'+':'')+x.delta_pct,
    node('span',labBps(x.worst_bps),x.met?'lab-green':'lab-red'),x.review?'Review':'—']));
  detail.append(node('h3',labLabel(row)+' · pool allocation'),
    node('p','Before '+labBps(row.before_bps)+' · Equal '+labBps(row.equal_bps)+' · DepthAtlas '+labBps(row.worst_bps)));
  labTable(detail,['Pool','Share','Base needed','Quote needed','USDC value'],row.pools.map(a=>[
    labels[a.venue]+' · '+a.id.slice(0,8),a.budget_pct+'%',a.base,a.quote,format(a.usdc)]));
  detail.append(node('h3','Required tokens across all markets'),node('p','Check each issuer separately. No balance check or automatic conversion.'));
  if(r.required.length)labTable(detail,['Asset','Issuer','Amount'],r.required.map(t=>[t.asset.code,t.asset.issuer||'Native',t.amount]));
  else detail.append(node('p','No additional capital assigned.'));
}
function drawLab(){
  const r=lab.result,row=r.rows.find(x=>x.pair_id===lab.focus)||r.rows[0];
  lab.focus=row.pair_id;
  const chart=el('lab-chart'),summary=el('lab-summary'),detail=el('lab-detail'),proof=el('lab-evidence');
  for(const container of [chart,summary,detail,proof,el('lab-kpis')])container.replaceChildren();
  if(labPortfolio())labPortfolioView(r,row,chart,summary,detail);
  else labBacktest(r,row,chart,summary,detail);
  summary.append(node('p','* USDC / USDC uses distinct issuers. Select a market for issuer and pool details.'));
  proof.append(node('p','Base · '+asset(row.base)+' · '+row.base_usdc+' USDC'),
    node('p','Quote · '+asset(row.quote)+' · '+row.quote_usdc+' USDC'),
    node('p','Capture ages are descriptive. Observations are independent. Oracle publication time is unknown.'));
  const items=labPortfolio()?row.pools:row.strategies[0].allocations;
  for(const a of items)proof.append(node('p',labels[a.venue]+' · '+a.id));
  for(const a of row.excluded)proof.append(node('p','Excluded · '+a.id+' · '+readable(a.reason)));
  const display=(name,s)=>proof.append(node('p',name+' · '+new Date(s.observed_ms).toISOString()+' · '+s.ledger_consistency+' · '+s.capture_id));
  for(const f of labPortfolio()?[r.source_frame]:r.frames){
    display('Native',f.sources[row.pair_id]);display('Soroban',f.sources.soroban);
  }
  if(row.price_history)display('History',row.price_history.source);
}
