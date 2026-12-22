'use strict';
(()=>{
 if(location.hash==='#play'){location.replace('/decision');return}
 const $=id=>document.getElementById(id);
 const put=(id,s)=>$(id).textContent=s;
 const el=(tag,text='',cls='')=>{const x=document.createElement(tag);x.className=cls;x.textContent=text;return x;};
 const svg=(tag,attrs)=>{const x=document.createElementNS('http://www.w3.org/2000/svg',tag);
   for(const [k,v] of Object.entries(attrs))x.setAttribute(k,String(v));return x;};
 const fmt=(v,n=0)=>Number(v).toLocaleString('en-US',{maximumFractionDigits:n});
 const pct=v=>fmt(v,2)+'%';
 const date=ms=>new Date(ms).toISOString().slice(0,16).replace('T',' ')+' UTC';
 const mm=x=>Math.floor(x/60)+':'+String(Math.floor(x%60)).padStart(2,'0');
 const chapters=['Find the risk','Stress the pools','Allocate capital','Check the evidence','Inspect routes'];
 const starts=[0,16,38,64,75],exits=[0,10,25,50,75,90],methods=['depthatlas','equal','tvl','volume'];
 const title={depthatlas:'DepthAtlas',equal:'Equal split',tvl:'Pool value',volume:'Trade volume'};
 let routePair='aqua-usdc',time=0,started=null,frame=0,chapter=-1,exit=50,method='depthatlas',asset='AQUA',pool='aqua-usdc',data;
 const active=()=>started!==null;
 const code=n=>n.asset.code==='USDC'?(n.id===data.graph.root?'Circle USDC':'USDC · GCBY'):n.asset.code;
 const label=k=>k==='usdc-usdc'?'USDC / USDC*':k.split('-').map(a=>a==='yxlm'?'yXLM':a==='usdx'?'USDx':a.toUpperCase()).join(' / ');
 function check(d){
   if(d.kind!=='JUDGE_REPLAY'||d.network!=='MAINNET'||d.execution_authorized!==false||d.draft_authorized!==false||
      d.network_called!==false||d.engine!=='Rust'||d.policy_id!=='quotehive-stellar-freshness-v2'||!/^([0-9a-f]{64})$/.test(d.report_id)||
      d.trade_usdc!=='100'||d.target_bps!=='100'||d.budget_usdc!=='100000'||d.graph.nodes.length!==9||d.graph.edges.length!==9||
      d.anchors.length!==13||d.graph.end_ms!==d.archive.observed_ms||d.history.length!==6||d.cases.length!==6)return false;
   const r=d.routes?.plan;
   if(!r||r.execution_authorized!==false||d.routes.exit_pct!==50||r.rows.length!==9||r.before!==r.rows.filter(v=>v.prior).length||
      r.after!==r.rows.filter(v=>v.buy?.passes&&v.sell?.passes).length||Math.abs(r.rows.reduce((n,v)=>n+Number(v.allocated_usdc),0)-Number(r.spent_usdc))>0.000001||
      Math.abs(Number(r.spent_usdc)+Number(r.unused_usdc)-100000)>0.000001||!r.rows.every((v,i)=>v.pair_id===d.graph.edges[i].pair_id&&v.passes===(v.buy.passes&&v.sell.passes)))return false;
   return exits.every((e,i)=>{
     const c=d.cases[i],h=d.history[i];
     const count=k=>c.rows.filter(x=>Number(x[k])<=100).length;
     return c.exit_pct===e&&h.exit_pct===e&&c.rows.length===9&&c.rows.every((x,j)=>x.pool_id===d.graph.edges[j].pool_id&&
       x.pair_id===d.graph.edges[j].pair_id&&+x.spent_usdc>=0&&['before_bps','after_bps','equal_bps'].every(k=>+x[k]>=0&&+x[k]<=10000))&&
       c.covered===count('after_bps')&&c.before===count('before_bps')&&c.equal===count('equal_bps')&&
       Math.abs(c.rows.reduce((s,x)=>s+Number(x.spent_usdc),0)-Number(c.spent_usdc))<0.000001&&
       +c.spent_usdc<=100000&&Math.abs(Number(c.spent_usdc)+Number(c.remaining_usdc)-100000)<0.000001&&
       h.windows.length===12&&h.windows.every((w,j)=>w.entry===d.anchors[j].observed_ms&&w.exit===d.anchors[j+1].observed_ms&&
        w.entry<w.exit&&methods.every(k=>k==='volume'&&w[k]===null||Number.isInteger(w[k])&&w[k]>=0&&w[k]<=9))&&
       methods.every((k,j)=>{
         const s=h.summary[j],rows=h.windows.filter(w=>w[k]!==null);
         return s.method===k&&s.windows===rows.length&&['depthatlas',k].every(q=>
           Math.abs(100*rows.reduce((a,w)=>a+w[q],0)/(9*rows.length)-Number(q===k?s.pass_pct:s.matched_pct))<1e-6);
       });
   });
 }
 function choice(box,name,selected,fn){
   const b=el('button',name);b.setAttribute('aria-pressed',String(selected));b.addEventListener('click',fn);box.append(b);return b;
 }
 function note(title,body){
   $('tour-detail').replaceChildren(el('strong',title),el('span',body));
 }
 function graph(panel){
   const layout={'Circle USDC':[191,155],XLM:[369,80],AQUA:[369,235],yXLM:[512,38],BLND:[512,186],LSP:[505,285],
    SSLX:[67,46],'USDC · GCBY':[77,259],USDx:[49,155]};
   const draw=svg('svg',{viewBox:'0 0 580 324','aria-hidden':'true',class:'tour-graph'});
   const list=data.graph.nodes;
   const byId=id=>code(list.find(n=>n.id===id));
   const focus=list.find(n=>code(n)===asset);
   const labels=el('div','','tour-coins');
   for(const e of data.graph.edges){
     const [x1,y1]=layout[byId(e.a)],[x2,y2]=layout[byId(e.b)];
     const hot=focus.pairs.includes(e.pair_id);
     draw.append(svg('line',{x1,y1,x2,y2,stroke:hot?'var(--gold)':'var(--grid)','stroke-width':hot?3:2}));
     if(hot)draw.append(svg('circle',{cx:(x1+x2)/2,cy:(y1+y2)/2,r:4,fill:'var(--gold)'}));
   }
   for(const [i,n] of list.entries()){
     const k=code(n);
     const b=choice(labels,k,k===asset,()=>{
       asset=k;paint();$('tour-visual').querySelector?.('[aria-pressed=true]')?.focus();
     });
     b.className='tour-coin coin-'+i;
     b.title=n.id;
   }
   panel.append(draw,labels);
   note(asset+' · '+focus.pairs.length+' pools',pct(focus.top_pct)+' of mapped '+asset+' reserves sit in '+label(focus.top_pair)+'.');
 }
 function matrix(panel,c,plan){
   const field=!plan?'before_bps':method==='equal'?'equal_bps':'after_bps';
   const grid=el('div','','tour-grid');
   for(const r of c.rows){
     const ok=+r[field]<=100;
     const b=choice(grid,'',r.pair_id===pool,()=>{
       pool=r.pair_id;
       for(const x of grid.children)x.setAttribute('aria-pressed',String(x===b));
       describe(r);
     });
     b.className=ok?'pass':'miss';
     b.append(el('small',label(r.pair_id)),el('strong',pct(r[field]/100)),el('span',ok?'✓ On target':'× Above 1%'));
   }
   function describe(r){
     const amount=method==='equal'?100000/9:r.spent_usdc;
     note(label(r.pair_id),plan?'Allocation '+fmt(amount,2)+' USDC · cost '+pct(r.before_bps/100)+' → '+pct(r[field]/100):
       'Cost before withdrawal '+pct(data.cases[0].rows.find(x=>x.pair_id===r.pair_id).before_bps/100)+' · after '+pct(r[field]/100));
   }
   panel.append(grid);describe(c.rows.find(x=>x.pair_id===pool));
 }
 function chart(panel,h){
   const box=el('div','','tour-bars');
   for(const s of h.summary){
     const row=el('div','','tour-bar '+s.method);
     const heading=el('div');
     const total=s.windows*9,met=h.windows.reduce((a,w)=>a+(w[s.method]??0),0);
     heading.append(el('b',title[s.method]),el('span',met+' / '+total+'  ·  '+pct(s.pass_pct)));
     const meter=el('progress');meter.max=total;meter.value=met;meter.setAttribute('aria-label',title[s.method]+' passing market checks');
     row.append(heading,meter);box.append(row);
   }
   panel.append(box);
   const volume=h.summary[3];
   note('Matched volume data',volume.windows+' of 12 windows had trade data for every pair. DepthAtlas passed '+pct(volume.matched_pct)+' on that subset.');
 }
 function paint(){
   const c=data.cases[exits.indexOf(exit)],h=data.history[exits.indexOf(exit)];
   const visual=$('tour-visual'),actions=$('tour-choices'),insight=$('tour-insight');
   visual.replaceChildren();actions.replaceChildren();insight.replaceChildren();
   for(const [i,b] of [...$('chapters').children].entries())b.setAttribute('aria-current',i===chapter?'step':'false');
   put('tour-kicker',['01   /   STELLAR LIQUIDITY','02   /   WITHDRAWAL TEST','03   /   RECOVERY PLAN','04   /   HISTORICAL REPLAY','05   /   MAINNET ROUTES'][chapter]);
   const metric=(big,text)=>insight.append(el('strong',big),el('span',text));
   function choices(items,selected,set){
     for(const [k,name] of items){
       choice(actions,name,k===selected,()=>{set(k);paint();actions.querySelector?.('[aria-pressed=true]')?.focus();});
     }
   }
   if(chapter===0){
     put('tour-title','Where would you put 100,000 USDC?');
     put('tour-copy','You manage liquidity across nine Stellar pools. Keep the trading cost of a 100 USDC order at or below 1% in both directions.');
     put('chart-heading','Liquidity dependencies');put('chart-scope','Select an asset');
     graph(visual);
     metric('9 pools','Two USDC issuers, tracked separately. Lines show mapped pools.');
   }else if(chapter===1){
     put('tour-title','What if '+exit+'% of liquidity leaves?');
     put('tour-copy','Change the withdrawal across all nine pools. Fees and price impact determine which markets still meet the 1% limit.');
     put('chart-heading','Cost without new capital');put('chart-scope','Select a pool');
     actions.setAttribute('aria-label','Withdrawal size');
     choices(exits.map(x=>[x,x+'%']),exit,x=>{exit=x;});
     metric(c.before+' / 9','markets still on target before intervention.');
     matrix(visual,c,false);
   }else if(chapter===2){
     put('tour-title','Which pools should get funded?');
     put('tour-copy','Compare an equal split with funding the least expensive recoveries first. Both plans share the same 100,000 USDC ceiling.');
     put('chart-heading','Cost after funding');put('chart-scope',exit+'% withdrawal');
     actions.setAttribute('aria-label','Allocation method');
     choices([['equal','Equal split'],['depthatlas','DepthAtlas']],method,x=>{method=x;});
     const q=method==='depthatlas';
     metric((q?c.covered:c.equal)+' / 9','on target with '+fmt(q?c.spent_usdc:100000)+' USDC '+(q?'modeled spend. Equal split covers '+c.equal+'.':'allocated. DepthAtlas covers '+c.covered+'.'));
     matrix(visual,c,true);
   }else if(chapter===3){
     put('tour-title','Would it hold up one hour later?');
     put('tour-copy','Each hour, Rust allocates using only earlier observations. It tests each plan on the next reserves at the same '+exit+'% withdrawal. Costs are simulated.');
     put('chart-heading','Checks within the 1% limit');put('chart-scope','12 hourly windows');
     const link=el('a','Explore all nine markets ↗','primary');link.href='/#decisions';actions.append(link);
     metric(pct(h.summary[0].pass_pct),'passed with DepthAtlas vs '+pct(h.summary[1].pass_pct)+' with equal funding.');
     chart(visual,h);
   }else{
    const x=data.routes,r=x.plan,view=r.rows.find(i=>i.pair_id===routePair);
    put('tour-kicker','05   /   MAINNET ROUTES   /   FIXED CASE');
    put('tour-title','Can another path free up capital?');
    put('tour-copy','In a separate 50% withdrawal example, Aquarius handles the AQUA purchase. The return path splits through XLM. The model can now fund AQUA / BLND instead.');
    put('chart-heading','Capital by market');put('chart-scope','100,000 USDC cap');
    actions.setAttribute('aria-label','Inspect a route decision');
    choices(['aqua-usdc','aqua-blnd','aqua-lsp'].map(k=>[k,label(k)]),routePair,k=>{routePair=k;});
    metric(r.before+' → '+r.after+' / 9','within the cost limit after '+fmt(r.spent_usdc,2)+' USDC of simulated deposits.');
    const box=el('div','','route-scene');
    const item=(name,value,css='')=>{const line=el('div','',css);line.append(el('span',name),el('strong',value));box.append(line)};
    item(label(routePair),view.passes?'Within 1%':'Above 1%','route-name');
    item('Native plan',fmt(view.original_usdc,2)+' USDC');
    item('With routing',fmt(view.allocated_usdc,2)+' USDC','highlight');
    item('Buy / sell cost',fmt(view.buy.cost_bps,2)+' / '+fmt(view.sell.cost_bps,2)+' bps');
    item('Total reserve',fmt(r.unused_usdc,2)+' USDC');
    visual.append(box);
    note('Ledger '+x.ledger,routePair==='aqua-usdc'?'Already covered. The sale splits 70% Aquarius and 30% native, then uses SDEX.':routePair==='aqua-blnd'?'The additional deposit brings both directions under the ceiling.':'Even this plan leaves one pair outside the target.');
    const link=el('a','Try the current plan ↗','primary');link.href='/atlas#capital-network';actions.append(link);
   }
   put('tour-clock',chapter===4?'Separate recording · '+date(data.routes.at)+' · 50% exit':chapter===3?'Recorded · '+date(h.windows[0].entry)+' → '+date(h.windows.at(-1).exit):
     'Archived · '+date(data.archive.observed_ms)+' · * Different USDC issuers');
   $('tour-prev').disabled=chapter===0;
   put('tour-next',chapter===4?'Finish':'Next →');
 }
 function refresh(){
   const next=starts.filter(x=>x<=time).length-1;
   if(next!==chapter){chapter=next;paint();}
   put('tour-time',mm(time)+' / 1:30');$('tour-seek').value=Math.floor(time);
   put('tour-play',active()?'Ⅱ Pause':time>=90?'↻ Replay':time>0?'▶ Resume':'▶ Start 90s demo');
 }
 function stop(){
   if(active()){time=Math.min(90,(performance.now()-started)/1000);started=null;cancelAnimationFrame(frame);}
 }
 function tick(){
   if(!active())return;
   time=Math.min(90,(performance.now()-started)/1000);
   if(time>=90)started=null;
   else frame=requestAnimationFrame(tick);
   refresh();
 }
 function play(){
   if(active()){stop();refresh();return;}
   if(time>=90){time=0;exit=50;asset='AQUA';pool='aqua-usdc';method='depthatlas';}
   started=performance.now()-time*1000;tick();
 }
 function seek(value){stop();time=Math.max(0,Math.min(value,90));refresh();}
 async function init(){
   try{
     const response=await fetch('/api/tour');
     if(!response.ok)throw Error();
     data=await response.json();if(!check(data))throw Error();
     for(const [i,name] of chapters.entries()){
       const b=el('button');b.append(el('span','0'+(i+1)),el('b',name));b.addEventListener('click',()=>seek(starts[i]));$('chapters').append(b);
     }
     $('tour-method').append(el('p',data.method),el('p','The 90-step funding grid assumes both tokens are available. Each market is tested separately. The map covers native pools only. The history sample is short. Chapter five uses a separate recorded 50% scenario. Route report '+data.routes.source_id+'.'),
       el('p','Evidence ID · '+data.report_id));
     $('tour-proof').addEventListener('toggle',()=>{if($('tour-proof').open){stop();refresh();}});
     $('tour-play').addEventListener('click',play);
     $('tour-seek').addEventListener('input',e=>seek(Number(e.target.value)));
     $('tour-prev').addEventListener('click',()=>seek(starts[Math.max(0,chapter-1)]));
     $('tour-next').addEventListener('click',()=>seek(starts[chapter+1]??90));
     $('tour-download').addEventListener('click',()=>{
       stop();refresh();
       const a=el('a');a.download='depthatlas-tour-'+data.report_id.slice(0,12)+'.json';
       a.href=URL.createObjectURL(new Blob([JSON.stringify(data,null,2)],{type:'application/json'}));a.click();
       setTimeout(()=>URL.revokeObjectURL(a.href),1000);
     });
     document.addEventListener('visibilitychange',()=>{if(document.hidden){stop();refresh();}});
     window.addEventListener('pagehide',()=>{stop();refresh();});
     refresh();$('tour-loading').hidden=true;$('tour-app').hidden=false;
     if(location.hash==='#archive'&&!document.hidden)play();
   }catch{
     $('tour-app').hidden=true;$('tour-loading').hidden=false;
     put('tour-loading','Could not validate the local replay. Reload the page or open the workspace.');
   }
 }
 init();
})();
