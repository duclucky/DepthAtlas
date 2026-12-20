'use strict';
const radar=(()=>{
  let view='map',focus=null;
  const panes={map:'Liquidity dependencies',shock:'Liquidity contagion',benchmark:'Allocation benchmark',desk:'Protocol desk',alerts:'Early warning',report:'Protocol intelligence'};
  let revision=0;
  const label=n=>n.asset.code!=='USDC'?n.asset.code:n.asset.issuer===USDC?'USDC · Circle':'USDC · GCBY';
  const name=a=>a.issuer?a.code+':'+a.issuer:'native';
  const fmt=v=>v==null?'Unknown':(Number(v)>0?'+':'')+format(v,4)+'%';
  const cash=v=>'$'+format(v);
  const positive=v=>healthNumber(v)&&+v>0;
  const pct=v=>healthNumber(v)&&+v>=0&&+v<=100;
  function valid(r){
    const g=r.liquidity_map;
    if(!g||g.method!=='NATIVE_GRAPH_V1'||g.root!==name(defaultPair.quote)||g.end_ms!==r.frame.observed_ms||
       !positive(g.total_usdc)||!positive(g.hhi)||+g.hhi>1||g.nodes.length!==9||g.edges.length!==9||
       new Set(g.nodes.map(n=>n.id)).size!==9||new Set(g.edges.map(e=>e.pair_id)).size!==9)return false;
    if(g.start&&(!decisionScope({...r,frame:g.start},r.params)||g.start.observed_ms>=r.frame.started_ms))return false;
    const ids=g.nodes.map(n=>n.id);
    if(!g.edges.every(e=>{
      const x=r.rows.find(y=>y.pair_id===e.pair_id);
      return x&&x.pool_id===e.pool_id&&name(x.base)===e.a&&name(x.quote)===e.b&&ids.includes(e.a)&&ids.includes(e.b)&&
        positive(e.value_usdc)&&[e.lp_change_pct,e.depth_change_pct,e.reserve_delta_usdc].every(v=>v===null||g.start&&healthNumber(v));
    }))return false;
    if(!g.nodes.every(n=>n.id===name(n.asset)&&pct(n.share_pct)&&pct(n.top_pct)&&positive(n.reserve_usdc)&&
      positive(n.hhi)&&+n.hhi<=1&&n.pairs.includes(n.top_pair)&&n.disconnected.every(i=>ids.includes(i)&&i!==n.id)&&
      plannerSameTree(n.pairs,g.edges.filter(e=>e.a===n.id||e.b===n.id).map(e=>e.pair_id))))return false;
    return validSignals(r)&&validReports(r);
  }
  function setup(){
    for(const k of Object.keys(panes))click('rd-'+k,()=>{if(decisions.scan){view=k;render();}});
    on('rd-focus','change',()=>select(el('rd-focus').value));
  }
  function select(id){
    if(!decisions.scan)return;
    focus=id;render();
  }
  function mount(r){
    const s=el('rd-focus'),g=r.liquidity_map;
    if(!g.nodes.some(n=>n.id===focus))focus=g.root;
    s.replaceChildren();
    for(const n of g.nodes){
      const o=node('option',label(n));o.value=n.id;s.append(o);
    }
    render();
  }
  function render(){
    revision++;
    const r=decisions.scan,g=r.liquidity_map,n=g.nodes.find(x=>x.id===focus);
    el('rd-focus').value=n.id;
    for(const k of Object.keys(panes))el('rd-'+k).setAttribute('aria-pressed',String(view===k));
    put('rd-title',panes[view]);
    put('rd-asof',(r.coverage.mode==='ARCHIVED'?'Archive':'Recorded')+' · '+(g.start?stamp(g.start.observed_ms)+' → ':'')+
      stamp(g.end_ms)+(r.coverage.stalled?' · Stale data · alerts paused':'')+' · Native pools only');
    const root=el('rd-view');root.replaceChildren();
    if(view==='map')paintMap(r,n,root);
    if(view==='shock')paintShock(r,n,root);
    if(view==='benchmark')paintBenchmark(r,n,root);
    if(view==='desk')paintDesk(r,n,root);
    if(view==='alerts')paintAlerts(r,n,root);
    if(view==='report')paintReport(r,n,root);
  }
  function metrics(parent,items){
    const box=node('div','','rd-metrics');
    for(const [k,v] of items){
      const m=node('div');m.append(node('small',k),node('strong',v));box.append(m);
    }
    parent.append(box);
  }
  function paintMap(r,n,root,shock=null){
    const g=r.liquidity_map;
    const coords={'USDC · Circle':[34,48],XLM:[61,26],AQUA:[62,72],yXLM:[86,14],BLND:[87,56],LSP:[84,87],
      SSLX:[15,14],'USDC · GCBY':[15,86],USDx:[10,48]};
    const at=id=>coords[label(g.nodes.find(y=>y.id===id))];
    const grid=node('div','','rd-map-grid'),plot=node('div','','rd-plot'),side=node('div','','rd-side');
    const draw=(tag,attrs)=>{
      const o=document.createElementNS('http://www.w3.org/2000/svg',tag);
      for(const [k,v] of Object.entries(attrs))o.setAttribute(k,String(v));return o;
    };
    const svg=draw('svg',{'aria-hidden':true,width:'100%',height:'100%'});
    for(const e of g.edges){
      const [x,y]=at(e.a),[u,v]=at(e.b);
      svg.append(draw('line',{x1:x+'%',y1:y+'%',x2:u+'%',y2:v+'%',
        'stroke-width':1.5+8*Math.sqrt(+e.value_usdc/+g.total_usdc),opacity:shock||n.pairs.includes(e.pair_id)?1:.32,
        stroke:shock?(shock.affected.includes(e.pair_id)?'var(--red)':'var(--grid)'):
          e.lp_change_pct==null?'var(--grid)':+e.lp_change_pct>0?'var(--green)':+e.lp_change_pct<0?'var(--red)':'var(--muted)'}));
    }
    plot.append(svg);
    for(const assetNode of g.nodes){
      const [x,y]=at(assetNode.id),b=node('button',label(assetNode),'rd-dot');
      b.className+=' rd-at-'+x+'-'+y;
      if(shock){
        const x=shock.rows.find(z=>z.id===assetNode.id);
        b.className+=' rd-impact-'+(x?(x.stressed.best?x.exposure:'LOST'):'ROOT');
        b.disabled=true;
      }
      b.setAttribute('aria-pressed',String(assetNode.id===n.id));
      b.title=asset(assetNode.asset)+' · '+cash(assetNode.reserve_usdc);
      b.addEventListener('click',()=>{select(assetNode.id);el('rd-view').querySelector?.('.rd-dot[aria-pressed=true]')?.focus();});
      plot.append(b);
    }
    const lost=n.disconnected.map(i=>label(g.nodes.find(z=>z.id===i)));
    if(shock){
      side.append(node('strong','Routes meeting target · 8 exits'));
      metrics(side,['Before','Stressed','After funding'].map((k,i)=>[k,shock.covered[i]+' / 8']).concat([['Modeled spend',cash(shock.spent_usdc)]]));
      side.append(node('p','Red = directly exposed · gold = changed alternative or downstream route · dashed = disconnected. Red edges mark the shock.','rd-note'));
      grid.append(plot,side);root.append(grid);return;
    }
    side.append(node('strong',label(n)+' · '+n.pairs.length+' pools'),node('small',n.asset.issuer||'Stellar native asset','rd-issuer'));
    metrics(side,[['Token reserves',cash(n.reserve_usdc)],['Share of map',format(n.share_pct)+'%']]);
    side.append(node('p',n.id===g.root?'Circle USDC is the reference asset for all nine pool marks.':
      lost.length?'Without '+label(n)+', '+lost.join(', ')+' would lose the mapped path to Circle USDC.':
      'Removing this asset isolates no other asset from Circle USDC on this map.'));
    side.append(node('small','Pool / share supply change / marked pool value'));
    for(const e of g.edges.filter(e=>n.pairs.includes(e.pair_id))){
      const row=node('div','','rd-market');
      row.append(node('b',labLabel(r.rows.find(x=>x.pair_id===e.pair_id))),node('span',fmt(e.lp_change_pct),
        +e.lp_change_pct<0?'rd-down':+e.lp_change_pct>0?'rd-up':''),node('span',cash(e.value_usdc)));
      side.append(row);
    }
    grid.append(plot,side);root.append(grid,node('p','Select an asset. Line width reflects pool value in Circle USDC. Green = net LP shares issued, red = net shares burned, gray = flat or unknown. Changes are net across snapshots, not transfers between pools.','rd-note'));
  }
  function field(box,title,options){
    const wrap=node('label',title),s=node('select');
    for(const [value,text] of options){
      const o=node('option',text);o.value=value;s.append(o);
    }
    s.value=options[0][0];wrap.append(s);box.append(wrap);return s;
  }
  function exportAnalysis(parent,data,live){
    const button=node('button','Export analysis · JSON','secondary');
    button.addEventListener('click',()=>{
      if(!live())return;
      const a=node('a');
      a.href=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)+'\n'],{type:'application/json'}));
      a.download='depthatlas-'+data.kind.toLowerCase()+'-'+data.report_id.slice(0,12)+'.json';
      a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);
    });
    parent.append(button);
  }
  function sameFrame(d,r,p){
    return decisionScope(d,p)&&!d.coverage.stalled&&d.frame.observed_ms===r.frame.observed_ms&&
      Object.keys(r.frame.sources).every(k=>d.frame.sources[k].capture_id===r.frame.sources[k].capture_id);
  }
  function validShock(d,r,p){
    const g=r.liquidity_map, ids=g.nodes.filter(n=>n.id!==g.root).map(n=>n.id);
    const hit=p.shock.type==='outage'?[p.shock.pair]:p.shock.type==='system'?g.edges.map(x=>x.pair_id):
      g.nodes.find(n=>n.id===(p.shock.type==='depeg'?g.root:p.shock.focus)).pairs.slice();
    if(!sameFrame(d,r,p)||d.kind!=='CONTAGION'||d.method!=='NATIVE_EXIT_PATHS_V1'||
       !plannerSameTree(d.affected,hit.sort())||!plannerSameTree(d.rows.map(x=>x.id),ids)||
       fdUnits(d.spent_usdc)+fdUnits(d.remaining_usdc)>fdUnits(p.budget_usdc)||d.sequence.length>90||
       new Set(d.allocations.map(x=>x.pair_id)).size!==d.allocations.length||
       d.allocations.reduce((a,x)=>a+x.units,0)!==d.sequence.length||
       !d.allocations.every(x=>g.edges.some(e=>e.pair_id===x.pair_id)&&x.pair_id!==p.shock.pair&&
         x.units===d.sequence.filter(k=>k===x.pair_id).length&&healthNumber(x.spent_usdc)))return false;
    return ['before','stressed','recovered'].every((stage,i)=>
      d.covered[i]===d.rows.filter(x=>x[stage].met).length&&d.rows.every(x=>{
        const s=x[stage];
        return ['DIRECT','INDIRECT','UNCHANGED'].includes(x.exposure)&&
          plannerSameTree(s.best,s.options[0]??null)&&s.met===(!!s.best&&+s.best.loss_bps<=+p.target_bps)&&
          s.options.every(t=>{
            let a=x.id;
            for(const k of t.route){
              const e=g.edges.find(z=>z.pair_id===k);
              if(!e||(i>0&&k===p.shock.pair)||![e.a,e.b].includes(a))return false;
              a=e.a===a?e.b:e.a;
            }
            return a===g.root&&[t.loss_bps,t.output_usdc,t.swap_bps].every(healthNumber);
          });
      }));
  }
  function paintShock(r,n,root){
    if(r.coverage.stalled){root.append(node('p','Recording paused. Use archived data or refresh the scanner.'));return;}
    const controls=node('div','','rd-tools da-controls'),out=node('div');
    const mode=field(controls,'Scenario',[['asset',label(n)+' · LP exit'],['system','All pools · LP exit'],['outage','Pool offline'],['depeg','Circle USDC · depeg']]);
    const pct=field(controls,'Shock size',[70,10,25,50,75,90].map(x=>[String(x),x+'%']));
    const pool=field(controls,'Pool',n.pairs.map(k=>[k,labLabel(r.rows.find(x=>x.pair_id===k))]));
    const run=node('button','Simulate shock','primary');
    controls.append(run);
    const help=node('p','','rd-note');
    function reset(){
      revision++;out.replaceChildren();run.disabled=false;
      pool.disabled=mode.value!=='outage';pct.disabled=['depeg','outage'].includes(mode.value);
      help.textContent=(mode.value==='depeg'?'Payout fixed at $0.95 per Circle USDC. Other marks and pool balances stay fixed.':
        mode.value==='outage'?'This pool cannot route trades or receive recovery capital.':'LPs remove the selected share of reserves before new funding.')+
        ' Each asset exits independently to Circle USDC. Single best path · static marks · no execution. The scanner objective applies to the benchmark only in this lab.';
    }
    for(const s of [mode,pct,pool])s.addEventListener('change',reset);
    reset();root.append(controls,help,out);
    run.addEventListener('click',async()=>{
      if(decisions.scan!==r)return;
      holdDecision();const version=++revision;
      const live=()=>revision===version&&decisions.scan===r&&decisions.active&&plannerSameTree(r.params,dsParams());
      const shock={focus:n.id,type:mode.value,pct:mode.value==='outage'?100:mode.value==='depeg'?5:+pct.value,pair:mode.value==='outage'?pool.value:null};
      const p={...r.params,observed_ms:r.frame.observed_ms,shock};
      run.disabled=true;out.replaceChildren(node('p','Comparing paths and allocating one shared budget…'));
      try{
        const d=await request('/api/contagion',p);
        if(!live())return;
        if(!validShock(d,r,p))throw Error();
        out.replaceChildren();paintMap(r,n,out,d);
        const names=id=>label(r.liquidity_map.nodes.find(x=>x.id===id));
        out.append(node('h3','Exit costs · basis points'));
        for(const x of d.rows){
          const det=node('details'),sum=node('summary','','rd-report-line');
          const cost=s=>s.best?format(s.best.loss_bps,2):'No route';
          sum.append(node('b',names(x.id)+' · '+readable(x.exposure)),node('span','Before '+cost(x.before)),
            node('span','Stress '+cost(x.stressed)),node('span','Funded '+cost(x.recovered)));
          det.append(sum);
          for(const k of ['before','stressed','recovered'])for(const o of x[k].options)
            det.append(node('p',readable(k)+' · '+o.route.join(' → ')+' · '+o.output_usdc+' USDC · swap '+format(o.swap_bps)+' bps · total '+format(o.loss_bps)+' bps','rd-note'));
          out.append(det);
        }
        out.append(node('h3','Recovery order · '+cash(d.remaining_usdc)+' unused'),
          node('p','First allocation order. Each of 90 steps favors more passing exits, then smaller combined misses. Local search may miss a better allocation.','rd-note'));
        for(const x of d.allocations)out.append(node('p',x.pair_id+' · '+cash(x.spent_usdc)+' · '+x.units+' slices'));
        exportAnalysis(out,d,live);
      }catch{if(live())out.replaceChildren(node('p','Unable to verify this simulation. Refresh the scanner and retry.'));}
      finally{if(revision===version)run.disabled=false;}
    });
  }
  const methods={quotehive:'DepthAtlas',equal:'Equal split',tvl:'Pool value',volume:'Trade volume'};
  function validBenchmark(d,r,p){
    if(!sameFrame(d,r,p)||d.kind!=='BENCHMARK'||d.method!=='MATCHED_WALK_FORWARD_V1'||
       d.windows.length>12||!plannerSameTree(d.summary.map(x=>x.method),Object.keys(methods))||
       !d.anchors.every(frame=>decisionScope({...d,frame},p)))return false;
    const keys=r.rows.map(x=>x.pair_id);
    if(!d.windows.every((w,i)=>w.entry<=w.decision&&w.decision<w.exit&&(!i||w.entry>=d.windows[i-1].exit)&&
      d.anchors.some(a=>a.observed_ms===w.entry)&&d.anchors.some(a=>a.observed_ms===w.exit&&a.started_ms>w.decision)&&
      Object.keys(methods).every(k=>{
        const m=w.results[k];
        if(k==='volume'&&w.missing_volume.length)return !m;
        return m&&m.rows.length===9&&keys.every(a=>m.rows.some(x=>x.pair_id===a))&&
          m.covered===m.rows.filter(x=>x.met).length&&fdUnits(m.spent_usdc)<=fdUnits(p.budget_usdc)&&
          m.rows.reduce((sum,x)=>sum+x.units,0)<=90&&m.rows.every(x=>Number.isInteger(x.units)&&x.units>=0&&
            healthNumber(x.loss_bps)&&x.met===(+x.loss_bps<=+p.target_bps));
      })))return false;
    return d.summary.every(x=>{
      const list=d.windows.filter(w=>w.results[x.method]),count=k=>list.reduce((s,w)=>s+w.results[k].covered,0);
      const wins=list.filter(w=>w.results.quotehive.covered>w.results[x.method].covered).length;
      const ties=list.filter(w=>w.results.quotehive.covered===w.results[x.method].covered).length;
      return x.windows===list.length&&(!list.length||(x.wins===wins&&x.ties===ties&&x.losses===x.windows-wins-ties&&
        [x.pass_pct,x.qh_matched_pct,x.sd_pairs,x.mean_spend_usdc].every(healthNumber)&&
        Math.abs(+x.pass_pct-100*count(x.method)/list.length/9)<1e-6&&
        Math.abs(+x.qh_matched_pct-100*count('quotehive')/list.length/9)<1e-6));
    });
  }
  function paintBenchmark(r,n,root,desk=false){
    if(r.coverage.stalled){root.append(node('p','Recording paused. Use archived data or refresh the scanner.'));return;}
    const controls=node('div','','rd-tools da-controls'),out=node('div');
    const pct=field(controls,'Withdrawal stress',[50,0,10,25,75,90].map(x=>[String(x),x+'%']));
    const run=node('button',desk?'Build recovery plan':'Run benchmark','primary');
    controls.append(run);
    root.append(controls,node('p',desk?'Focus plan dedicates the entire budget to this issuer. Compare with the global split. Do not combine plans across issuers.':
      'Choose allocations from earlier reserves, then test the fixed LP positions at the next observation. All nine markets share one budget. No yield or live trades.','rd-note'),out);
    pct.addEventListener('change',()=>{revision++;run.disabled=false;out.replaceChildren();});
    run.addEventListener('click',async()=>{
      if(decisions.scan!==r)return;
      holdDecision();const version=++revision,p={...r.params,observed_ms:r.frame.observed_ms,exit_pct:+pct.value};
      const live=()=>revision===version&&decisions.scan===r&&decisions.active&&plannerSameTree(r.params,dsParams());
      run.disabled=true;out.replaceChildren(node('p','Replaying earlier allocations against later reserves…'));
      try{
        const d=await request('/api/benchmark',p);
        if(!live())return;
        if(!validBenchmark(d,r,p))throw Error();
        out.replaceChildren();
        if(desk){
          drawPlan(out,d,n,r);
          exportAnalysis(out,d,live);return;
        }
        if(!d.windows.length){
          out.append(node('p','No consecutive hourly observations in the last 12 hours. No comparison is available. The export contains the available observations and gaps.','rd-note'));
          const more=node('a','Check a longer period in Performance ↗');
          more.href='/performance';out.append(more);
          exportAnalysis(out,d,live);return;
        }
        showComparison(out,d.summary);
        out.append(node('h3','Window results · passing markets out of nine'));
        for(const w of d.windows){
          const det=node('details'),s=node('summary');
          s.textContent=stamp(w.entry)+' → '+stamp(w.exit);
          det.append(s);metrics(det,Object.entries(methods).map(([k,title])=>[title,w.results[k]?.covered??'—']));
          if(w.missing_volume.length)det.append(node('p','Volume comparison unavailable · '+w.missing_volume.join(', '),'rd-note'));
          for(const [k,x] of Object.entries(w.results)){
            const misses=x.rows.filter(m=>!m.met).map(m=>m.pair_id);
            det.append(node('p',methods[k]+' · '+cash(x.spent_usdc)+' · missed '+(misses.join(', ')||'none'),'rd-note'));
          }
          out.append(det);
        }
        out.append(node('p',(d.coverage.mode==='ARCHIVED'?'Irregular archive intervals.':'Hourly anchors over the latest 12 hours. Missing anchors are skipped.')+
          ' Volume uses observed trades over up to six hours. Gaps can bias weights. No comparison without observations for every pair.','rd-note'));
        exportAnalysis(out,d,live);
      }catch{if(live())out.replaceChildren(node('p','Benchmark could not be verified. Refresh the scanner and retry.'));}
      finally{if(revision===version)run.disabled=false;}
    });
  }
  function showComparison(out,rows){
    for(const x of rows){
      const card=node('div','','da-compare');
      card.append(node('strong',methods[x.method]+' · '+x.windows+' windows'));
      if(x.windows){
        metrics(card,[['Passed',format(x.pass_pct)+'%'],['DepthAtlas · matched',format(x.qh_matched_pct)+'%'],
          ['Std. dev. · pairs',format(x.sd_pairs)],['Avg. spend',cash(x.mean_spend_usdc)]]);
        if(x.method!=='quotehive')card.append(node('small','DepthAtlas '+x.wins+' wins / '+x.ties+' ties / '+x.losses+' losses · '+(x.saving_usdc==null?'No qualifying windows':
          'Mean spend reduction '+cash(x.saving_usdc)+' across '+x.noninferior_windows+' wins or ties')));
      }else card.append(node('p','Insufficient comparable evidence.','rd-note'));
      out.append(card);
    }
  }
  function paintDesk(r,n,root){
    const report=r.protocol_reports.find(x=>x.asset.id===n.id);
    const replay=node('a','Run independent issuer replay ↗');
    replay.href='/performance#issuer='+encodeURIComponent(n.id);
    root.append(replay);
    const loss=report.stress.find(x=>x.before<n.pairs.length);
    root.append(node('strong',label(n)+' · '+n.pairs.length+' connected markets'),node('small',asset(n.asset),'rd-issuer'));
    metrics(root,[['Largest allocation',format(n.top_pct)+'% · '+n.top_pair],
      ['Effective pools',format(1/Number(n.hhi))+' / '+n.pairs.length],
      ['Dependent assets',n.disconnected.map(k=>label(r.liquidity_map.nodes.find(a=>a.id===k))).join(', ')||'None'],
      ['First market miss',r.coverage.stalled?'Paused':loss?loss.exit_pct+'% exit':'None through 90%']]);
    root.append(node('p','Effective pools = inverse concentration across this asset’s reserves. Dependent assets lose a mapped path to Circle USDC without this node.','rd-note'));
    for(const m of report.markets){
      const row=node('div','','rd-report-line');
      row.append(node('b',m.market.pair_id),node('span',cash(m.market.value_usdc)+' pool'),
        node('span',m.top_venue?m.top_venue+' · '+format(m.top_pct)+'% depth':'Partial venue data'),node('span',m.warning.level));
      root.append(row);
    }
    root.append(node('h3','Issuer recovery · '+cash(r.params.budget_usdc)+' ceiling'));
    paintBenchmark(r,n,root,true);
    if(n.id==='native'||n.id===r.liquidity_map.root)oraclePanel(r,root);
    else root.append(node('p','No independent feed mapped for this issuer. Internal Circle USDC marks only.','rd-note'));
  }
  function drawPlan(out,d,n,r){
    const desk=d.desks.find(x=>x.asset.id===n.id),t=r.fire_drill.cases.find(x=>x.exit_pct===d.params.exit_pct);
    const plan=desk.plan;
    if(!plannerSameTree(desk.asset,n)||!plannerSameTree(plan.map(x=>x.pair_id).sort(),n.pairs.slice().sort())||
       !plan.every(x=>{
         const ref=t.rows.find(y=>y.pair_id===x.pair_id);
         return ref.pool_id===x.pool_id&&ref.state===x.global_state&&ref.before_bps===x.before_bps&&
           x.required_units===ref.required_units&&x.units===(x.state==='RESTORED'?x.required_units:0)&&
           ['INTACT','RESTORED','UNMET','DEFERRED'].includes(x.state);
       })||plan.reduce((a,x)=>a+x.units,0)>90||fdUnits(desk.spent_usdc)>fdUnits(d.params.budget_usdc)||
       desk.covered!==plan.filter(x=>['RESTORED','INTACT'].includes(x.state)).length||
       !desk.history.every(x=>x.tested===d.windows.length&&x.passed===d.windows.filter(w=>
         w.results.quotehive.rows.find(z=>z.pair_id===x.pair_id).met).length))throw Error();
    metrics(out,[['Global split',desk.global_covered+' / '+plan.length],['Issuer focus',desk.covered+' / '+plan.length],
      ['Focus spend',cash(desk.spent_usdc)],['Per restored pair',desk.cost_per_recovery?cash(desk.cost_per_recovery):'—']]);
    for(const x of plan){
      const h=desk.history.find(y=>y.pair_id===x.pair_id),line=node('div','','rd-report-line');
      line.append(node('b',x.pair_id+' · '+readable(x.state)),node('span',format(x.before_bps)+' bps before'),
        node('span',x.required_usdc===null?'Beyond grid':'Needs '+cash(x.required_usdc)),
        node('span','Global history · '+h.passed+' / '+h.tested));
      out.append(line);
    }
    out.append(node('p','Smallest passing allocations first. Deferred pairs need more shared budget. Unmet pairs never pass on this grid. Amounts are token equivalents, not verified holdings.','rd-note'),
      node('h3','Historical performance · global plans on these markets'),
      node('p','Each score uses later reserves. These scores use the global plan. Open the independent issuer replay to recalculate each hourly budget.','rd-note'));
    showComparison(out,desk.comparison);
  }
  function oracleCheck(rows,r){
    const source=r.frame.sources['xlm-usdc'].observed_ms*1000;
    if(!Array.isArray(rows)||rows.length!==2)throw Error();
    function feed(id){
      const o=rows.find(x=>x.price_feed_id===id);
      if(!o||o.channel_name!=='real_time'||o.exponent!==-8||
        ![o.price,o.confidence,o.feed_update_timestamp,o.publish_time,o.publisher_count].every(Number.isSafeInteger)||
        o.price<=0||o.confidence<0||o.confidence>=o.price||o.publisher_count<3||
        o.feed_update_timestamp>o.publish_time||o.publish_time>source||source-o.feed_update_timestamp>300000000)throw Error();
      return o;
    }
    const a=feed(23),b=feed(7),mark=Number(r.rows.find(x=>x.pair_id==='xlm-usdc').base_usdc);
    return {mid:a.price/b.price,low:(a.price-a.confidence)/(b.price+b.confidence),
      high:(a.price+a.confidence)/(b.price-b.confidence),basis:10000*(mark*b.price/a.price-1),
      at:Math.min(a.feed_update_timestamp,b.feed_update_timestamp)/1000};
  }
  function oraclePanel(r,root){
    const box=node('details'),file=node('input'),out=node('p','','rd-note');
    file.type='file';file.accept='.json';file.setAttribute('aria-label','Load offline Pyth JSON');
    box.append(node('summary','Cross-check XLM / Circle USDC · optional Pyth file'),
      node('p','Local JSON only. Real-time feed IDs 23 and 7, updated within five minutes before '+stamp(r.frame.sources['xlm-usdc'].observed_ms)+
        '. Generic USD prices cannot attest a Stellar issuer. No file upload, signature verification or allocation changes.','rd-note'),file,out);
    let read=0;
    file.addEventListener('change',async()=>{
      const id=++read;
      out.textContent='';
      try{
        const f=file.files[0];
        if(!f||f.size>16384)throw Error();
        const result=oracleCheck(JSON.parse(await f.text()),r);
        if(id!==read||decisions.scan!==r)return;
        out.textContent='Unverified file · '+stamp(result.at)+' · reference '+format(result.mid,7)+
          ' · confidence bounds '+format(result.low,7)+' – '+format(result.high,7)+' · pool difference '+format(result.basis)+' bps';
      }catch{if(id===read)out.textContent='No comparison. Check feed identities, times, publishers and price confidence.';}
    });
    root.append(box);
  }
  const signalNames={
    SHARP_DEPTH_LOSS:'Depth lost at least 10% in one interval',
    SUSTAINED_DECLINE:'Three declines with at least 2% lost',
    UNUSUAL_DROP:'Depth fell beyond its recent range',
    THIN_BUFFER:'A small exit breaks the target',
    MODEL_OVER_TARGET:'Already above the modeled cost target',
    VENUE_CONCENTRATION:'One sampled venue holds at least 90% of depth'
  };
  function validSignals(r){
    const w=r.early_warning;
    if(!w||w.method!=='DEPTH_WATCH_V1'||w.interval_ms!==300000||w.baseline_steps!==12||
       w.rows.length!==9||new Set(w.rows.map(x=>x.pair_id)).size!==9)return false;
    return w.rows.every(x=>{
      const row=r.rows.find(y=>y.pair_id===x.pair_id),t=x.trend;
      const breach=r.fire_drill.cases.find(c=>+c.rows.find(v=>v.pair_id===x.pair_id).before_bps>+r.params.target_bps);
      return row&&row.pool_id===x.pool_id&&x.evidence_id===row.evidence_id&&plannerSameTree(row.coverage,x.venue_gaps)&&
        ['CRITICAL','WARNING','WATCH','LIMITED','QUIET','PAUSED'].includes(x.level)&&
        (x.level==='PAUSED')===r.coverage.stalled&&x.first_breach_pct===(breach?.exit_pct??null)&&
        x.reasons.every(v=>Object.hasOwn(signalNames,v))&&(!r.coverage.stalled||!x.reasons.length)&&
        Number.isInteger(t.baseline)&&t.baseline>=0&&t.baseline<=12&&
        (t.change_pct===null||healthNumber(t.change_pct))&&(t.threshold_pct===null||healthNumber(t.threshold_pct))&&
        (r.coverage.mode==='ARCHIVED'?t.state==='ARCHIVE_NO_TREND':t.latest_slot===r.coverage.last_slot);
    });
  }
  function breachLabel(x){
    return x.level==='PAUSED'?'Paused':x.first_breach_pct==null?'No breach through 90%':
      x.first_breach_pct===0?'Fails at 0% exit':'First breach at '+x.first_breach_pct+'% exit';
  }
  function paintAlerts(r,n,root){
    const list=r.early_warning.rows;
    const summary=node('p',r.coverage.stalled?'Recording gap. Warning levels and stress thresholds are paused.':
      r.coverage.mode==='ARCHIVED'?'Archive · irregular observations. Only modeled stress and venue exposure are evaluated.':
      'Depth uses consecutive five-minute observations. An unusual drop requires 12 earlier changes. Signals describe observations, not predictions.','rd-note');
    const toggle=node('button','Show '+label(n)+' only','secondary');
    const rows=node('div','','rd-signals');
    let filtered=false;
    function draw(){
      rows.replaceChildren();
      toggle.textContent=filtered?'Show all nine markets':'Show '+label(n)+' only';
      toggle.setAttribute('aria-pressed',String(filtered));
      for(const x of list.filter(y=>!filtered||n.pairs.includes(y.pair_id))){
        const market=r.rows.find(y=>y.pair_id===x.pair_id);
        const line=node('div','','rd-signal'),id=node('div'),explain=node('div'),trend=node('div');
        const open=node('button','Inspect ↘','rd-link');
        open.setAttribute('aria-label','Inspect '+labLabel(market)+' in scanner');
        open.addEventListener('click',()=>{
          if(decisions.scan!==r)return;
          pickDecision(x.pair_id);holdDecision();el('ds-detail').focus?.();el('ds-detail').scrollIntoView?.({block:'center'});
        });
        id.append(node('b',labLabel(market)),node('small',x.level,'rd-level '+x.level));
        explain.append(node('b',breachLabel(x)),node('small',x.reasons.map(k=>signalNames[k]).join(' · ')||'No active rule'));
        if(x.venue_gaps.length)explain.append(node('small','Incomplete venue sample · concentration excluded'));
        const t=x.trend;
        trend.append(node('b',t.change_pct===null||r.coverage.stalled?'—':fmt(t.change_pct)+' depth'),
          node('small',readable(t.state)+(t.state==='READY'?' · threshold '+fmt(t.threshold_pct):' · '+t.baseline+'/12')));
        line.append(id,explain,trend,open);rows.append(line);
      }
    }
    toggle.addEventListener('click',()=>{filtered=!filtered;draw();});
    draw();root.append(summary,toggle,rows);
  }
  function validReports(r){
    const g=r.liquidity_map;
    if(!Array.isArray(r.protocol_reports)||r.protocol_reports.length!==9)return false;
    return r.protocol_reports.every((d,i)=>{
      const n=g.nodes[i];
      if(d.kind!=='PROTOCOL_INTELLIGENCE'||!decisionScope(d,r.params)||d.analyzed_ms!==r.analyzed_ms||
        !plannerSameTree(d.asset,n)||!plannerSameTree(d.coverage,r.coverage)||!plannerSameTree(d.frame,r.frame)||
        !plannerSameTree(d.start,g.start)||d.markets.length!==n.pairs.length||d.stress.length!==r.fire_drill.cases.length||
        d.review_pair!==(r.early_warning.rows.find(w=>n.pairs.includes(w.pair_id)&&['CRITICAL','WARNING','WATCH'].includes(w.level))?.pair_id??null))return false;
      if(!d.markets.every((x,j)=>{
        const k=n.pairs[j],m=r.rows.find(a=>a.pair_id===k);
        return sameAsset(x.base,m.base)&&sameAsset(x.quote,m.quote)&&x.worst_bps===m.before_bps&&
          x.top_venue===(m.coverage.length?null:m.top_venue)&&x.top_pct===(m.coverage.length?null:m.top_pct)&&
          plannerSameTree(x.market,g.edges.find(e=>e.pair_id===k))&&
          plannerSameTree(x.warning,r.early_warning.rows.find(w=>w.pair_id===k));
      }))return false;
      return d.stress.every((c,j)=>{
        const test=r.fire_drill.cases[j],rows=test.rows.filter(x=>n.pairs.includes(x.pair_id));
        const met=field=>rows.filter(x=>+x[field]<=+r.params.target_bps).length;
        return c.exit_pct===test.exit_pct&&c.before===met('before_bps')&&c.targeted===met('after_bps')&&
          c.equal===met('equal_bps')&&fdUnits(c.spent_usdc)===rows.reduce((a,x)=>a+fdUnits(x.spent_usdc),0n)&&
          plannerSameTree(c.restored,rows.filter(x=>x.state==='RESTORED').map(x=>x.pair_id));
      });
    });
  }
  function markdown(d){
    const a=d.asset;
    const lines=['# DepthAtlas · '+label(a)+' · Stellar Mainnet',asset(a.asset),
      'Read-only research · Freshness v2 · '+d.coverage.mode+(d.coverage.stalled?' · STALE / PAUSED':''),
      'Observation window '+(d.start?stamp(d.start.observed_ms):'Unknown')+' to '+stamp(d.frame.observed_ms),
      '## Exposure',cash(a.reserve_usdc)+' in token reserves · '+format(a.share_pct)+'% of mapped value · HHI '+a.hhi,
      'Largest exposure '+a.top_pair+' ('+a.top_pct+'%). Disconnected assets if removed from the map: '+(a.disconnected.join(', ')||'none'),
      '## Market review', 'First to inspect: '+(d.review_pair??'none')];
    for(const x of d.markets){
      const k=x.market.pair_id;
      lines.push('### '+k,asset(x.base)+' / '+asset(x.quote),'Pool '+x.market.pool_id,
        'LP shares '+fmt(x.market.lp_change_pct)+' · depth '+fmt(x.market.depth_change_pct)+' · reserve change at end marks '+(x.market.reserve_delta_usdc??'unknown')+' USDC',
        'Worst scanner cost '+x.worst_bps+' bps · '+x.warning.level+' · '+breachLabel(x.warning),
        x.warning.reasons.map(k=>signalNames[k]).join(' · ')||'No active rule',
        'Trend '+x.warning.trend.state+' · venue coverage gaps '+(x.warning.venue_gaps.join(', ')||'none'));
    }
    lines.push('## Modeled withdrawal stress',d.methodology,
      'Trade '+d.params.trade_usdc+' USDC · target '+d.params.target_bps+' bps · shared budget '+d.params.budget_usdc+' USDC · '+d.params.objective,
      d.coverage.stalled?'Recording gap. No allocation.':['| Exit | Before | Equal | Targeted | USDC used |','|---|---|---|---|---|',
      ...d.stress.map(s=>'| '+s.exit_pct+'% | '+s.before+' | '+s.equal+' | '+s.targeted+' | '+s.spent_usdc+' |')].join('\n'),
      '## Evidence','Report '+d.report_id);
    for(const f of [d.start,d.frame].filter(Boolean)){
      lines.push(stamp(f.observed_ms),...Object.entries(f.sources).map(([k,v])=>k+' · '+v.capture_id+' · ledgers '+v.freshness.observed_ledgers.join(', ')));
    }
    return lines.join('\n\n')+'\n';
  }
  function paintReport(r,n,root){
    const d=r.protocol_reports.find(z=>z.asset.id===n.id),tools=node('div','','rd-tools');
    const pairName=k=>labLabel(r.rows.find(x=>x.pair_id===k));
    for(const [suffix,title] of [['md','Download brief'],['json','Export evidence']]){
      const b=node('button',title,suffix==='md'?'primary':'secondary');
      b.addEventListener('click',()=>{
        if(decisions.scan!==r||focus!==n.id||view!=='report'||!plannerSameTree(r.params,dsParams()))return;
        const a=node('a'),isMd=suffix==='md';
        a.href=URL.createObjectURL(new Blob([isMd?markdown(d):JSON.stringify(d,null,2)+'\n'],
          {type:isMd?'text/markdown;charset=utf-8':'application/json'}));
        a.download='depthatlas-'+n.asset.code+'-'+d.report_id.slice(0,12)+'.'+suffix;
        a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000);
      });
      tools.append(b);
    }
    root.append(node('strong',label(n)+' · '+n.pairs.length+' native pools'),node('small',asset(n.asset),'rd-issuer'));
    metrics(root,[['Token reserves',cash(n.reserve_usdc)],['Top exposure',pairName(n.top_pair)+' · '+format(n.top_pct)+'%'],
      ['Concentration HHI',format(n.hhi,3)],['First to inspect',d.review_pair?pairName(d.review_pair):'—']]);
    for(const x of d.markets){
      const row=node('div','','rd-report-line');
      row.append(node('b',pairName(x.market.pair_id)),node('span','LP shares '+fmt(x.market.lp_change_pct)),
        node('span','Depth '+fmt(x.market.depth_change_pct)),node('span',breachLabel(x.warning)));
      root.append(row);
    }
    if(d.stress.length){
      root.append(node('h3','Markets on target · shared budget'));
      const chart=node('div','','rd-cases');
      for(const c of d.stress){
        const box=node('div');
        box.append(node('small',c.exit_pct+'% exit'),node('b',c.targeted+' / '+n.pairs.length),
          node('small','Equal '+c.equal+' · before '+c.before),node('span',cash(c.spent_usdc)));
        chart.append(box);
      }
      root.append(chart);
    }
    root.append(node('p',d.methodology,'rd-note'),tools);
  }
  return {setup,mount,valid};
})();
