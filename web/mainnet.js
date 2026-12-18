'use strict';
// DepthAtlas only reads Mainnet. Navigation, ranges and searches stay local.
const el = id => document.getElementById(id);
const HORIZON = 'https://horizon.stellar.org/', RPC = 'https://mainnet.sorobanrpc.com';
const USDC = 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN';
const AQUA = 'GBNZILSTVQZ4R7IKQDGHYGY2QXL5QOFJYQMXPKWRRM5PAV7Y4M67AQUA';
const captures = {market:null, history:null, pools:null, soroban:null, account:null};
const reports = {}, saved = {}, busy = new Set();
const labels = {native:'Stellar Native', aquarius:'Aquarius', soroswap:'Soroswap'};
const ranges = [1,6,12,24,168];
const modes = ['both','bids','asks'];
const filters = ['all',...Object.keys(labels)];
let publicReads=true;
let ready = false, accountGeneration = 0, range = 24, mode = 'both', filter = 'all';
let points = [], pointer = -1, expanded = false;
const defaultPair={id:'xlm-usdc',base:{code:'XLM',issuer:null},quote:{code:'USDC',issuer:USDC}};
let pairCatalog=[defaultPair], selectedPair=defaultPair, marketGeneration=0, pendingPair=false;
let automatic=false, nextRefresh=0, autoRunning=false, autoError=false;
let comparisonAges=[];
const sourceClockNodes={};
const refreshDelay=()=>[60,120,300].includes(Number(el('auto-interval').value))?Number(el('auto-interval').value)*1000:60000;
const identity=a=>a.code+'|'+(a.issuer??'');
const sameAsset=(a,b)=>identity(a)===identity(b);
const samePair=(assets,p)=>assets.length===2&&assets.some(a=>sameAsset(a,p.base))&&assets.some(a=>sameAsset(a,p.quote));
const on = (id,event,fn) => el(id).addEventListener(event,fn);
const click = (id,fn) => on(id,'click',fn);
const put = (id,text) => {const value=String(text??'—');if(el(id).textContent!==value)el(id).textContent=value;};
const stamp = at => new Date(at).toISOString().replace('T',' ').slice(0,16)+' UTC';
const format = (n,d=2) => Number(n).toLocaleString('en-US',{minimumFractionDigits:d,maximumFractionDigits:d});
const readable = value => value.replaceAll('_',' ').toLowerCase();
function node(tag,text='',cls=''){
  const n=document.createElement(tag);
  n.textContent=String(text??'Unknown');
  if(cls)n.className=cls;
  return n;
}
function select(prefix,options,value){
  for(const option of options)el(prefix+option).setAttribute('aria-pressed',String(option===value));
}
function line(root,label,value){root.append(node('dt',label),node('dd',value));}
function asset(a){return a.code+' · '+(a.issuer||'native');}
function coin(a){
  const kind = a.code==='XLM'&&!a.issuer?'xlm':a.code==='USDC'&&a.issuer===USDC?'usdc':
    a.code==='AQUA'&&a.issuer===AQUA?'aqua':'other';
  const n=node('span',({xlm:'',usdc:'$',aqua:'',other:a.code.slice(0,1)})[kind],'coin '+kind);
  n.title=asset(a);
  return n;
}
function pair(assets){
  const n=node('span','','coins');
  n.append(...assets.map(coin));
  return n;
}
function age(at){
  if(!Number.isFinite(at))return 'Unknown';
  const seconds=Math.floor((Date.now()-at)/1000);
  if(seconds<0)return 'Clock ahead';
  if(seconds<60)return seconds+'s ago';
  if(seconds<3600)return Math.floor(seconds/60)+'m ago';
  if(seconds<86400)return Math.floor(seconds/3600)+'h ago';
  return Math.floor(seconds/86400)+'d ago';
}
function renderClocks(){
  for(const {n,source,at} of comparisonAges){
    const value=(saved[source]?'Saved · ':'Observed · ')+stamp(at)+' · '+age(at);
    if(n.textContent!==value)n.textContent=value;
  }
  const root=el('source-clocks');
  for(const [kind,label] of Object.entries({history:'Chart',market:'Order book',pools:'Native pools',soroban:'Soroban pools'})){
    if(!sourceClockNodes[kind]){
      const box=node('div','','source-clock'),badge=node('button',label+' ↻','source-refresh'),text=node('span');
      badge.addEventListener('click',()=>refresh(kind));
      box.append(badge,text);root.append(box);
      sourceClockNodes[kind]={box,badge,text};
    }
    const {box,badge,text}=sourceClockNodes[kind],report=reports[kind];
    badge.disabled=!ready||!publicReads||busy.has(kind)||busy.has('cache')||pendingPair;
    const value=busy.has(kind)?'Reading…':report?(saved[kind]?'Saved · ':'Observed · ')+age(report.observed_ms):'Unavailable';
    if(text.textContent!==value)text.textContent=value;
    box.title=report?stamp(report.observed_ms)+' · '+report.ledger_consistency:'';
  }
  feedSummary();
  put('auto-toggle',automatic?'Pause auto refresh':'Start auto refresh');
  el('auto-toggle').setAttribute('aria-pressed',String(automatic));
  el('auto-toggle').disabled=!ready||!publicReads;
  if(!publicReads)put('auto-status','Offline demo · saved sources only');
  else if(!automatic)put('auto-status',autoError?'Paused after a read error. Retry manually.':'Paused');
  if(automatic)put('auto-status',document.hidden?'Paused while tab is hidden':
    !['','market'].includes(window.location.hash.slice(1))?'Paused outside Market':
    busy.size?'Reading Mainnet…':'Next read in '+Math.max(0,Math.ceil((nextRefresh-Date.now())/1000))+'s');
}
async function autoTick(){
  renderClocks();
  if(decisions.enabled)await decisionTick();
  if(healthActive())await healthTick();
  if(analysisUI.enabled)await reviewTick();
  if(plannerWatch.enabled)await plannerTick();
  if(!automatic||!ready||document.hidden||!el('decisions-view').hidden||!['','market'].includes(window.location.hash.slice(1))||
    Date.now()<nextRefresh||busy.size||autoRunning)return;
  autoRunning=true;
  try{await refreshAll();}finally{autoRunning=false;}
}
// The cache only replays validated public captures. A failed live read never
// silently substitutes a saved source, even when other sources succeeded.
let pairCache=false, savedMode=false, pairOnly=true, priorPools={}, pinnedDemo=false;
function feedSummary(){
  if(!pairCache)return;
  const active=Object.keys(remote).filter(k=>reports[k]),stored=active.filter(k=>saved[k]).length;
  const state=busy.size?(busy.has('cache')?'Loading saved data':'Reading Mainnet'):
    !active.length?'No sources available':pinnedDemo?'Pinned demo':
    stored===active.length?'Saved data':stored?'Mixed sources':'Mainnet reads';
  const action=!publicReads?'Offline · read only':savedMode?'Saved mode · read only':'Live mode · read only';
  const note=!busy.size&&active.length<4?(savedMode?' · Some saved sources unavailable.':' · Incomplete coverage. Try Saved data.') : '';
  put('feed-summary',selectedPair.base.code+' / '+selectedPair.quote.code+' · '+state+
    ' · '+active.length+'/4 sources · '+action+note);
  el('feed-saved').setAttribute('aria-pressed',String(savedMode));
  el('feed-live').setAttribute('aria-pressed',String(!savedMode));
  el('feed-live').disabled=!ready||!publicReads||busy.size>0||demoLoading;
  el('feed-saved').disabled=!ready||demoLoading||busy.has('cache');
}
function clearMarket(){
  priorPools={};
  for(const k of Object.keys(remote)){
    clear(k);put(k+'-status','No capture loaded.');
  }
  put('stamp','No market snapshot');el('stamp').title='';
  renderBook();renderSeries();renderPools();renderComparison();renderClocks();plannerLabels();
}
function loadSelection(){
  if(busy.size){pendingPair=true;return;}
  return savedMode?loadSaved():refreshAll();
}
function continueSelection(){
  if(!busy.size&&pendingPair){
    pendingPair=false;
    return loadSelection();
  }
}
async function loadSaved(){
  const id=selectedPair.id,generation=marketGeneration;
  busy.add('cache');feedSummary();plannerLabels();
  try{
    const result=await request('/api/pair-cache?pair='+encodeURIComponent(id));
    if(generation!==marketGeneration)return;
    if(result?.pair_id!==id||result.mode!=='SAVED'||result.network!=='MAINNET'||
       result.network_called!==false||result.execution_authorized!==false||!result.sources)
      throw new Error('Invalid saved market scope.');
    for(const kind of Object.keys(remote)){
      try{
        const row=result.sources[kind];
        if(!row)throw new Error('No verified saved data for this source.');
        display(kind,row,true);
        const earlier=result.previous?.[kind];
        if(earlier&&['pools','soroban'].includes(kind)&&earlier.observed_ms<row.observed_ms){
          try{scope(earlier,kind);priorPools[kind]=earlier;}catch{delete priorPools[kind];}
        }
      }catch(e){fail(kind,e);}
    }
  }catch(e){
    if(generation===marketGeneration)for(const kind of Object.keys(remote))fail(kind,e);
  }finally{
    busy.delete('cache');
    if(generation===marketGeneration)for(const k of Object.keys(remote))update(k);
    continueSelection();
  }
}
function useSaved(){
  if(!ready||!pairCache||demoLoading||busy.has('cache'))return;
  automatic=false;autoError=false;savedMode=true;pinnedDemo=false;marketGeneration++;
  invalidatePlanner('Loading saved pool data…',true);
  clearMarket();
  return loadSelection();
}
function beginLive(){
  if(!ready||!publicReads||busy.size||demoLoading)return;
  savedMode=false;pinnedDemo=false;
  return refreshAll();
}
function reserveDelta(p,venue,q){
  const source=venue==='native'?'pools':'soroban';
  const earlier=priorPools[source];
  if(!earlier||earlier.observed_ms>=reports[source].observed_ms)return null;
  const pools=venue==='native'?earlier.pools:earlier.venues.find(v=>v.venue===venue&&v.network_verified)?.pools;
  const old=pools?.find(row=>row.id===p.id&&samePair(row.reserves.map(x=>x.asset),selectedPair));
  const previous=old?.reserves.find(v=>sameAsset(v.asset,q.asset));
  if(!previous||!(Number(previous.amount)>0))return null;
  const delta=100*(Number(q.amount)/Number(previous.amount)-1);
  return (delta>0?'+':'')+format(delta,3)+'% since '+stamp(earlier.observed_ms);
}
function choosePair(id,read=true){
  const candidate=pairCatalog.find(p=>p.id===id);
  if(!ready||!candidate||candidate.id===selectedPair.id)return;
  selectedPair=candidate;marketGeneration++;
  if(pairCache){
    pinnedDemo=false;pairOnly=true;filter='all';el('pool-query').value='';
    el('pool-pair-select').value=id;manualReference=false;
  }
  invalidatePlanner('Asset pair changed. Evaluate a new scenario.',true);
  resetPlannerInventory();
  el('planner-reference').value='';
  el('pair-select').value=id;
  el('planner-pair-select').value=id;
  put('market-title',candidate.base.code+' / '+candidate.quote.code);
  el('pair').replaceChildren(pair([candidate.base,candidate.quote]));
  put('quote-unit',candidate.quote.code);
  put('volume-unit','Volume ('+candidate.base.code+')');
  put('book-price-unit','Price ('+candidate.quote.code+')');
  el('canvas').setAttribute('aria-label','Interval average price in '+candidate.quote.code+' and '+candidate.base.code+' volume. Use arrow keys to explore.');
  for(const k of ['market','history','pools']){
    clear(k);put(k+'-status',publicReads&&read?'Selected pair changed. Reading Mainnet…':'No saved capture loaded for this pair.');
  }
  put('pair-identities',asset(candidate.base)+' / '+asset(candidate.quote));
  if(pairCache){
    clearMarket();
    if(read)return loadSelection();
    return;
  }
  plannerLabels();
  renderBook();renderSeries();renderPools();renderComparison();
  if(read&&publicReads){if(busy.size)pendingPair=true;
  else void refreshAll();}
}
function matchingPools(){
  const result=[];
  for(const p of reports.pools?.pools||[])result.push({p,venue:'native',source:'pools'});
  for(const v of reports.soroban?.venues||[]){
    for(const p of v.pools)if(p.state==='OBSERVED_LEDGER_STORAGE')result.push({p,venue:v.venue,source:'soroban'});
  }
  return result.filter(({p})=>samePair(p.reserves.map(q=>q.asset),selectedPair));
}
function renderComparison(){
  const rows=matchingPools(),root=el('comparison-rows');root.replaceChildren();comparisonAges=[];
  put('comparison-title','Compare '+selectedPair.base.code+' / '+selectedPair.quote.code+' pools');
  const label=a=>a.code+(selectedPair.base.code===selectedPair.quote.code?' · '+a.issuer.slice(0,5)+'…'+a.issuer.slice(-4):'');
  put('compare-base',label(selectedPair.base)+' reserve');
  put('compare-quote',label(selectedPair.quote)+' reserve');
  put('comparison-count',rows.length);
  for(const {p,venue,source} of rows){
    const r=reports[source],tr=node('tr');
    const name=node('td'),dl=node('details');
    dl.append(node('summary',labels[venue]),node('p',p.id));
    for(const a of [selectedPair.base,selectedPair.quote])dl.append(node('p',asset(a)));
    name.append(dl);
    tr.append(name,node('td',readable(p.type||'unknown')),node('td',p.fee_bps==null?'Unknown':p.fee_bps+' bps'));
    for(const a of [selectedPair.base,selectedPair.quote]){
      const q=p.reserves.find(q=>sameAsset(q.asset,a));
      const value=node('td',q.amount+' '+label(a)),delta=reserveDelta(p,venue,q);
      if(delta)value.append(node('span',delta,'reserve-delta'));
      tr.append(value);
    }
    const clock=node('td',(saved[source]?'Saved · ':'Observed · ')+stamp(r.observed_ms)+' · '+age(r.observed_ms));
    comparisonAges.push({n:clock,source,at:r.observed_ms});
    tr.append(clock,
      node('td',(p.read_ledger??r.ledger?.sequence??'Unknown')+' · '+readable(r.ledger_consistency)));
    root.append(tr);
  }
  el('comparison-empty').hidden=rows.length>0;
  put('comparison-note','Exact reserves aligned by asset issuer. Native pools cover the selected pair; Aquarius reads up to 10 catalog entries, Soroswap checks 3 fixed pairs. Each source has its own clock. Fees do not determine total swap cost.');
}
function scope(r,kind){
  const kinds={pools:'POOL_RESEARCH',market:'MARKET_RESEARCH',account:'ACCOUNT_RESEARCH',soroban:'SOROBAN_POOL_RESEARCH',history:'HISTORY_RESEARCH'};
  if(r?.network!=='MAINNET'||r.provenance!=='OBSERVED_MAINNET'||r.source!==(kind==='soroban'?RPC:HORIZON)||
     r.execution_authorized!==false||r.draft_authorized!==false||r.freshness?.policy_id!=='quotehive-stellar-freshness-v2'||
     r.kind!==kinds[kind]||!/^[a-f0-9]{64}$/.test(r.capture_id))throw new Error('Mainnet read-only scope could not be verified.');
  if(kind==='pools'&&!Array.isArray(r.pools))throw new Error('Invalid pool data.');
  if(kind==='market'&&(!Array.isArray(r.asks)||!Array.isArray(r.bids)))throw new Error('Invalid order book.');
  if(kind==='soroban'){
    if(r.kind!=='SOROBAN_POOL_RESEARCH'||!Array.isArray(r.venues))throw new Error('Invalid venue data.');
    for(const v of r.venues){
      if(!['aquarius','soroswap'].includes(v.venue)||v.execution_authorized!==false||
         v.pools.some(p=>p.execution_authorized!==false||(p.state==='OBSERVED_LEDGER_STORAGE'&&v.network_verified!==true)))
        throw new Error('Venue network or read-only scope was not verified.');
    }
  }
  if(['history','market'].includes(kind)&&(!r.base||!r.quote||
    !sameAsset(r.base,selectedPair.base)||!sameAsset(r.quote,selectedPair.quote)))throw new Error('Chart pair mismatch.');
  if(kind==='pools'&&r.pools.some(p=>!samePair(p.reserves.map(q=>q.asset),selectedPair)))throw new Error('Pool pair mismatch.');
}
function clear(kind){
  if(kind==='account')el('account-hint').hidden=false;
  captures[kind]=null;
  delete reports[kind];
  el('download-'+kind).disabled=true;
  put(kind+'-error','');
  el(kind+'-evidence').hidden=true;
  el(kind+'-evidence').replaceChildren();
}
function evidence(kind,r){
  const root=el(kind+'-evidence'),dl=node('dl');
  line(dl,'Network','Stellar MAINNET · read only');
  line(dl,'Provider',r.source);
  if(r.catalog_source)line(dl,'Catalog',r.catalog_source);
  line(dl,'Captured at',new Date(r.observed_ms).toISOString());
  if(r.ledger){
    line(dl,'Ledger',r.ledger.sequence);
    line(dl,'Ledger close',r.ledger.closed_at);
    line(dl,'Ledger age proxy',r.ledger_age_ms+' ms at analysis');
  }else line(dl,'Read ledgers',(r.read_ledgers||r.ledgers).join(', ')||'Unknown');
  if(kind==='market'||kind==='history'){
    line(dl,'Base asset',asset(r.base));line(dl,'Quote asset',asset(r.quote));
  }
  line(dl,'Read consistency',r.ledger_consistency);
  line(dl,'Source / oracle publication','Unknown');
  line(dl,'Freshness','v2 · age is descriptive, no universal one-second expiry');
  line(dl,'Capture ID',r.capture_id);
  const details=node('details');
  details.append(node('summary','Evidence limits'));
  for(const reason of r.blockers||[])details.append(node('p',readable(reason)));
  root.replaceChildren(dl,details);
  root.hidden=false;
  captures[kind]=r.capture_id;
  if(kind==='account')el('account-hint').hidden=true;
  el('download-'+kind).disabled=false;
}
async function request(path,body){
  const resp=await fetch(path,body===undefined?undefined:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});
  const r=await resp.json();
  if(resp.status===503&&r.error==='RECORDING_NOT_READY')throw new Error('RECORDING_NOT_READY');
  if(!resp.ok)throw new Error(r.error==='ACCOUNT_NOT_FOUND'?'This address was not found on Mainnet.':'Mainnet read unavailable. Please retry.');
  return r;
}
function renderBook(){
  const r=reports.market;
  const root=el('book-rows');
  root.replaceChildren();
  put('best-bid',r?.best_bid); put('best-ask',r?.best_ask); put('spread',r?.spread_bps);
  put('mid',r?.mid?format(r.mid,7):null);
  for(const side of ['asks','bids']){
    if(!r||(mode!=='both'&&mode!==side))continue;
    let total=0;
    const rows=r[side].slice(0,mode==='both'?5:10).map(v=>({...v,total:total+=Number(v.horizon_amount)}));
    if(side==='asks')rows.reverse();
    for(const v of rows){
      const row=node('div','','columns level '+side);
      const raw=Number(v.horizon_amount);
      row.title=(side==='asks'?'Ask':'Bid')+' · '+v.price+' '+selectedPair.quote.code+' · '+v.horizon_amount+' raw';
      const bar=node('i');bar.style.width=(100*v.total/total)+'%';
      row.append(node('b',side==='asks'?'Ask':'Bid','sr'));
      row.append(bar,node('span',v.price),node('span',raw<.01?'<0.01':format(raw)),node('span',v.total<.01?'<0.01':format(v.total)));
      root.append(row);
    }
  }
  el('book-empty').hidden=root.children.length>0;
  put('book-empty',busy.has('market')?'Reading order book…':r?'No offers on this side':'Order book unavailable');
  select('mode-',modes,mode);
}
function renderSeries(){
  const r=reports.history, key=range===168?'long':'short',step=key==='long'?3600000:300000;
  const end=r?.ends[key],start=end-range*3600000;
  points=r?r.series[key].filter(v=>v.time>=start&&v.time<end):[];
  pointer=-1;
  el('tooltip').hidden=true;
  const last=points.at(-1);
  const full=points.length===range*3600000/step;
  const period=range===168?'7d':range+'h';
  put('high-label',period+' VWAP high');put('low-label',period+' VWAP low');
  select('range-',ranges,range);
  el('plot-empty').hidden=points.length>0;
  put('plot-empty',busy.has('history')?'Reading price history…':r?'No reported trades in this window. Try 7D.':
    busy.has('cache')?'Loading saved chart…':'Price history unavailable');
  put('chart-coverage',r?points.length+' / '+range*3600000/step+' intervals with trades'+
    (last?' · Last interval starts '+stamp(last.time):'')+(full?'':' · Gaps left blank'):'');
  el('change').hidden=!last;
  put('price',last?format(last.price,7):null);
  if(last){
    const delta=(Number(last.price)/Number(points[0].price)-1)*100;
    put('change',full?(delta>=0?'↗ +':'↘ ')+format(delta)+'%':'Partial');
    el('change').className=full?(delta>=0?'gain':'loss'):'';
  }
  const prices=points.map(v=>Number(v.price));
  put('high',last?format(Math.max(...prices),7):null);
  put('low',last?format(Math.min(...prices),7):null);
  put('volume',last?format(points.reduce((a,v)=>a+Number(v.volume),0),2):null);
  put('trades',last?format(points.reduce((a,v)=>a+v.trades,0),0):null);
  draw();
}
// The x axis uses the actual UTC buckets. Missing intervals break the line.
function draw(){
  const canvas=el('canvas'),w=canvas.clientWidth,h=canvas.clientHeight;
  if(!w||!h)return;
  const scale=window.devicePixelRatio||1;
  canvas.width=w*scale;canvas.height=h*scale;
  if(!points.length)return;
  const g=canvas.getContext('2d'),css=getComputedStyle(canvas);
  const color=k=>css.getPropertyValue('--'+k).trim();
  g.scale(scale,scale);
  const width=w-70,top=16,bottom=h-28,base=bottom-h*.19;
  const prices=points.map(v=>Number(v.price)),lo=Math.min(...prices),hi=Math.max(...prices);
  const pad=Math.max((hi-lo)*.08,.000001),height=hi-lo+2*pad;
  const step=range===168?3600000:300000;
  const start=reports.history.ends[range===168?'long':'short']-range*3600000;
  const dx=width/(range*3600000/step-1);
  const x=i=>(points[i].time-start)/step*dx;
  const y=i=>top+(hi+pad-prices[i])/height*(base-top);
  const line=(x1,y1,x2,y2,stroke)=>{
    g.beginPath();g.moveTo(x1,y1);g.lineTo(x2,y2);g.strokeStyle=stroke;g.stroke();
  };
  g.font='12px "Segoe UI", sans-serif';
  g.fillStyle=color('muted');g.textBaseline='middle';g.textAlign='right';
  g.setLineDash([3,4]);
  for(let i=0;i<=4;i++){
    const pos=top+(base-top)*i/4;
    line(0,pos,width,pos,color('grid'));
    g.fillText((hi+pad-height*i/4).toFixed(height<.0005?6:5),w-2,pos);
  }
  const ticks=w<480?3:6;
  for(let i=0;i<=ticks;i++){
    const t=new Date(start+Math.round(i*(range*3600000/step-1)/ticks)*step);
    const at=width*i/ticks;
    g.textAlign=i===0?'left':'center';
    g.fillText(range===168?t.toLocaleDateString('en-US',{month:'short',day:'numeric',timeZone:'UTC'}):t.toISOString().slice(11,16),at,h-9);
  }
  g.setLineDash([]);
  const volume=Math.max(...points.map(v=>Number(v.volume)));
  points.forEach((p,i)=>{
    g.fillStyle=prices[i]<prices[i-1]?color('red'):color('green');
    g.globalAlpha=.48;
    g.fillRect(x(i),bottom,Math.max(1,dx*.73),-Math.max(1,p.volume/volume*h*.16));
  });
  g.globalAlpha=1;
  const area=g.createLinearGradient(0,top,0,bottom);
  area.addColorStop(0,color('shade'));area.addColorStop(1,'transparent');
  g.lineJoin='round';g.lineWidth=2;
  for(let i=0;i<points.length;i++){
    const first=i;
    g.beginPath();g.moveTo(x(i),y(i));
    while(i+1<points.length&&points[i+1].time-points[i].time===step){i++;g.lineTo(x(i),y(i));}
    g.strokeStyle=color('gold');g.stroke();
    g.lineTo(x(i),bottom);g.lineTo(x(first),bottom);g.closePath();g.fillStyle=area;g.fill();
    if(first===i){g.fillStyle=color('gold');g.fillRect(x(i)-1,y(i)-1,3,3);}
  }
  const idx=pointer<0?points.length-1:pointer;
  const px=x(idx),py=y(idx);
  g.lineWidth=1;g.setLineDash([4,4]);
  if(pointer>=0)line(px,0,px,bottom,color('muted'));
  line(0,py,width,py,color('shade'));
  g.setLineDash([]);
  for(const radius of [9,4]){
    g.beginPath();g.arc(px,py,radius,0,2*Math.PI);
    g.fillStyle=color(radius===9?'shade':'gold');g.fill();
  }
  if(pointer>=0){
    const p=points[idx],tip=el('tooltip');
    tip.hidden=false;tip.style.left=Math.max(0,Math.min(w-184,px+(px>width/2?-186:12)))+'px';
    tip.replaceChildren(node('small',stamp(p.time)),node('strong',p.price+' '+selectedPair.quote.code),node('span',format(p.volume)+' '+selectedPair.base.code));
  }
}

function poolDetail(p,venue){
  const detail=node('dl');
  line(detail,'Pool ID',p.id);
  line(detail,'Venue',labels[venue]);
  line(detail,'Pool type',p.type?readable(p.type):'Unknown');
  line(detail,'Fee',p.fee_bps==null?'Unknown':p.fee_bps+' bps');
  for(const q of p.reserves){
    line(detail,q.asset.code+' reserve',q.amount);
    const delta=reserveDelta(p,venue,q);
    if(delta)line(detail,'Reserve change',delta);
    line(detail,'Issuer',q.asset.issuer||'Native asset');
    if(q.asset.contract)line(detail,'Contract',q.asset.contract+' · '+q.asset.decimals+' decimals');
  }
  if(venue==='native'){
    line(detail,'Total shares',p.total_shares);
    line(detail,'Trustlines',p.total_trustlines);
  }else{
    line(detail,'Read ledger',p.read_ledger);
    line(detail,'Live until ledger',p.live_until_ledger);
    line(detail,'WASM hash',p.wasm_hash);
    line(detail,'Source identity','Not attested');
  }
  line(detail,'Last modified ledger',p.last_modified_ledger);
  line(detail,'Captured at',stamp(reports[venue==='native'?'pools':'soroban'].observed_ms));
  return detail;
}
function poolRow({p,venue}){
  const row=node('details','','pool'), summary=node('summary','','grid');
  const assets=p.reserves.map(q=>q.asset);
  const name=node('span','','pool-name');
  name.append(pair(assets),node('strong',assets.map(a=>a.code).join(' / ')));
  const source=node('span',labels[venue],'venue '+venue);
  const fee=node('span',p.fee_bps==null?'Unknown':format(p.fee_bps/100)+'%','fee');
  summary.append(name,source,node('span',p.type==='stable'?'Stable':'Constant product','type'),fee);
  for(const q of p.reserves.slice(0,2)){
    const n=node('span',Number(q.amount)>0&&Number(q.amount)<.01?'<0.01':format(q.amount),'reserve');
    n.append(node('em',' '+q.asset.code));n.title=q.amount+' '+asset(q.asset);summary.append(n);
  }
  summary.append(node('span','›','chev'));
  const open=node('button','Open market & compare ↗','secondary');
  open.addEventListener('click',()=>{
    const match=pairCatalog.find(candidate=>samePair(assets,candidate));
    if(match){choosePair(match.id);window.location.hash='market';route();}
    else guide('Market unavailable','This asset pair is outside the supported market list. Exact reserves and issuers remain available here.');
  });
  row.append(summary,poolDetail(p,venue),open);
  return row;
}
function renderPools(){
  const native=reports.pools, dex=reports.soroban;
  const rows=[],coverage=[];
  const nativeRoot=el('pool-rows'), dexRoot=el('soroban-rows');
  nativeRoot.replaceChildren();dexRoot.replaceChildren();
  if(native){
    for(const p of native.pools){
      rows.push({p,venue:'native'});
      const info=node('details');
      info.append(node('summary','Stellar Native · '+p.fee_bps+' bps'),node('p',p.id));
      nativeRoot.append(info);
    }
    coverage.push('Native '+native.pool_count+' / 20 max');
  }
  for(const v of dex?.venues||[]){
    const box=node('details'),label=labels[v.venue];
    const observed=v.pools.filter(p=>p.state==='OBSERVED_LEDGER_STORAGE');
    coverage.push(label+' '+observed.length+(v.venue==='aquarius'?' / 10 max':' / 3 pairs')+
      (v.state==='OBSERVED_LEDGER_STORAGE'?'':' · '+readable(v.state)));
    box.append(node('summary',label+' · '+(v.state==='OBSERVED_LEDGER_STORAGE'?'Reserves observed':readable(v.state))),
      node('p','Reported total: '+(v.catalog_count??'Unknown')+' · Scoped observations: '+v.catalog_observed));
    for(const p of v.pools){
      if(p.state==='OBSERVED_LEDGER_STORAGE')rows.push({p,venue:v.venue});
      box.append(node('p',p.id+' · '+(p.type||p.state)+' · fee: '+(p.fee_bps==null?'Unknown':p.fee_bps+' bps')));
    }
    for(const reason of v.blockers)box.append(node('p',readable(reason)));
    dexRoot.append(box);
  }
  const match=({p})=>samePair(p.reserves.map(q=>q.asset),selectedPair);
  rows.sort((a,b)=>Number(match(b))-Number(match(a)));
  const query=el('pool-query').value.trim().toLowerCase();
  const selected=pairCache&&pairOnly;
  el('pool-scope').setAttribute('aria-pressed',String(selected));
  put('pool-scope',selected?selectedPair.base.code+' / '+selectedPair.quote.code+' only':'All loaded pairs');
  el('pool-scope').title=selected?'Show all pools in these captures':'Show the selected pair only';
  const shown=rows.filter(({p,venue})=>(!selected||match({p}))&&(filter==='all'||venue===filter)&&
    [p.id,labels[venue],...p.reserves.flatMap(q=>[q.asset.code,q.asset.issuer,q.asset.contract])].some(s=>s?.toLowerCase().includes(query)));
  select('filter-',filters,filter);
  el('pool-list').replaceChildren(...shown.map(poolRow));
  put('count',shown.length);
  el('pool-empty').hidden=shown.length>0;
  put('pool-empty',rows.length?'No pools match. Try another asset or venue.':
    busy.has('pools')||busy.has('soroban')?'Reading reserves…':'No verified reserves available.');
  put('coverage',coverage.join('   •   ')||'Bounded Mainnet coverage');
  put('pool-stamp',['pools','soroban'].map(k=>(k==='pools'?'Native':'Soroban')+' · '+
    (reports[k]?(saved[k]?'Saved ':'Observed ')+stamp(reports[k].observed_ms):busy.has(k)?'Reading…':'Unavailable')).join('     /     '));
}
const remote={market:'/api/market',history:'/api/history',pools:'/api/pools',soroban:'/api/soroban-pools'};
function update(kind){
  if(kind==='pools'||kind==='soroban')invalidatePlanner('Pool data changed. Evaluate a new scenario.');
  if(pairCache&&['history','market'].includes(kind))syncReference();
  if(kind==='market')renderBook();
  else if(kind==='history')renderSeries();
  else renderPools();
  const active=Object.keys(remote).filter(k=>reports[k]);
  const book=reports.market,chart=reports.history;
  const source=saved[chart?'history':'market']?'Saved snapshot':'Snapshot';
  const anchor=chart||book;
  put('stamp',anchor?source+' · '+new Date(anchor.observed_ms).toLocaleString('en-GB',
    {day:'numeric',month:'short',year:'numeric',hour:'2-digit',minute:'2-digit',timeZone:'UTC'})+' UTC':
    busy.size?'Reading Mainnet…':'No market snapshot');
  el('stamp').title=active.map(k=>k+' · '+stamp(reports[k].observed_ms)).join('\n');
  el('load-market').disabled=!ready||!publicReads||busy.size>0;
  put('refresh-text',busy.size?'Refreshing…':'Refresh data');
  for(const key of ['soroban','pools'])el('load-'+key).disabled=!ready||!publicReads||busy.has(key)||busy.has('cache')||pendingPair;
  renderComparison();renderClocks();
  plannerLabels();
}
function display(kind,r,archived){
  scope(r,kind);
  evidence(kind,r);
  reports[kind]=r;saved[kind]=archived;
  put(kind+'-error','');
  let status=(archived?'Saved':'Observed')+' · '+stamp(r.observed_ms);
  if(kind==='soroban'){
    const count=r.venues.flatMap(v=>v.pools).filter(p=>p.state==='OBSERVED_LEDGER_STORAGE').length;
    status+=count?' · '+count+' pool reserves · bounded coverage':' · No verified pool reserves.';
  }
  if(kind==='pools')status+=' · '+r.pool_count+' native pool'+(r.pool_count===1?'':'s')+' · first 20 maximum';
  put(kind+'-status',status);
}
function fail(kind,error){
  clear(kind);
  put(kind+'-status','Read unavailable');
  put(kind+'-error',({history:'Chart',market:'Order book',pools:'Native pools',soroban:'Soroban pools'})[kind]+
    ' · '+(error.message||'Read unavailable.'));
}
async function refresh(kind){
  if(!ready||!publicReads||demoLoading||busy.has(kind)||busy.has('cache')||pendingPair)return;
  savedMode=false;pinnedDemo=false;
  if(pairCache&&['pools','soroban'].includes(kind)&&reports[kind])priorPools[kind]=reports[kind];
  const generation=marketGeneration;
  busy.add(kind);clear(kind);update(kind);put(kind+'-status','Reading Mainnet…');
  try{
    const suffix=kind!=='soroban'&&selectedPair.id!=='xlm-usdc'?'?pair='+encodeURIComponent(selectedPair.id):'';
    const result=await request(remote[kind]+suffix);
    if(generation!==marketGeneration)return;
    display(kind,result,false);
  }
  catch(e){
    if(generation===marketGeneration){
      fail(kind,e);
      if(['pools','soroban'].includes(kind))plannerStopWatch('Paused after a source read error. Retry manually.');
      if(automatic){automatic=false;autoError=true;put('auto-status','Paused after a read error. Retry manually.');}
    }
  }
  finally{
    busy.delete(kind);update(kind);
    continueSelection();
  }
}
async function refreshAll(){
  if(!ready||!publicReads||demoLoading||busy.size)return;
  await Promise.all(Object.keys(remote).map(refresh));
  if(automatic)nextRefresh=Date.now()+refreshDelay();
}
function invalidateAccount(){
  accountGeneration++;
  clear('account');
  el('account-result').hidden=true;
  for(const id of ['account-summary','balance-rows','offer-rows'])el(id).replaceChildren();
  put('account-status','Use a public address beginning with G. Never enter a secret key.');
}
function tableRow(root,...values){
  const tr=node('tr');
  tr.append(...values.map(v=>node('td',v)));
  el(root).append(tr);
}
async function account(event){
  event.preventDefault();
  if(!ready||!publicReads||el('load-account').disabled)return;
  const address=el('account-address').value.trim();
  invalidateAccount();
  const generation=accountGeneration;
  if(!/^G[A-Z2-7]{55}$/.test(address)){
    put('account-error','Enter a 56-character public Stellar address.');
    return;
  }
  el('load-account').disabled=true;
  put('account-status','Reading public Mainnet account…');
  try{
    const r=await request('/api/account',{account_id:address});
    if(generation!==accountGeneration)return;
    if(r.account_id!==address)throw new Error('Account identity mismatch.');
    scope(r,'account');
    evidence('account',r);
    const dl=el('account-summary');
    line(dl,'Public account',r.account_id);
    line(dl,'Sequence',r.sequence);
    line(dl,'Minimum XLM reserve',r.native_minimum_balance??'Unknown');
    line(dl,'Offer coverage',r.offer_history_complete?'Last page reached':'Incomplete bounded read');
    for(const b of r.balances)tableRow('balance-rows',asset(b.asset),b.balance,b.selling_liabilities,b.buying_liabilities);
    for(const o of r.offers)tableRow('offer-rows',o.id,asset(o.selling),asset(o.buying),o.amount,o.price_r.n+'/'+o.price_r.d);
    if(!r.offers.length){
      const tr=node('tr'),cell=node('td',r.offer_history_complete?'No open offers.':'No offers in the pages returned.');
      cell.colSpan=5;tr.append(cell);el('offer-rows').append(tr);
    }
    el('account-result').hidden=false;
    put('account-status',stamp(r.observed_ms)+' · '+r.offer_count+' open offer'+(r.offer_count===1?'':'s')+' in this capture');
  }catch(e){
    if(generation!==accountGeneration)return;
    clear('account');
    put('account-error',e.message);
    put('account-status','Read unavailable');
  }finally{
    el('load-account').disabled=!publicReads;
  }
}
async function download(kind){
  put('export-error','');
  const id=captures[kind];
  if(!id)return;
  try{
    const resp=await fetch('/api/captures/'+id);
    if(!resp.ok)throw new Error('Capture unavailable.');
    const text=await resp.text();
    if(captures[kind]!==id)return;
    const b=JSON.parse(text);
    const expected={market:'MARKET_CAPTURE',history:'HISTORY_CAPTURE',pools:'POOL_CAPTURE',
      soroban:'MAINNET_DEX_CAPTURE',account:'ACCOUNT_CAPTURE'};
    if(b.network!=='MAINNET'||b.kind!==expected[kind]||b.source!==(kind==='soroban'?RPC:HORIZON))
      throw new Error('Capture scope mismatch.');
    const url=URL.createObjectURL(new Blob([text],{type:'application/json'}));
    const a=document.createElement('a');
    a.href=url;a.download='depthatlas-mainnet-'+kind+'-'+id.slice(0,12)+'.json';
    a.click();
    setTimeout(()=>URL.revokeObjectURL(url),1000);
  }catch(e){put('export-error',e.message);}
}

function route(){
  const hash=window.location.hash.slice(1);
  const page=decisions.enabled&&(!hash||hash==='decisions')?'decisions':hash==='strategy'&&lab.enabled?'strategy':hash==='soroban'?'pools':hash==='health'&&healthEnabled?'health':['pools','evidence','account','planner'].includes(hash)?hash:'market';
  for(const key of ['market','pools','evidence','account','planner','health','strategy','decisions']){
    el('nav-'+key).setAttribute('aria-current',page===key?'page':'false');
    if(key!=='pools')el(key+'-view').hidden=page!==key;
  }
  el('pool-view').hidden=!['market','pools'].includes(page);
  el('feed-strip').hidden=!pairCache||page==='health'||page==='strategy'||page==='decisions';
  if(decisions.enabled)decisionRoute(page);
  if(page!=='strategy'&&analysisUI.enabled)stopReview();
  if(page==='health')openHealth();
  else if(health.auto||health.running)pauseHealth();
  el('comparison-view').hidden=page!=='market';
  el('pool-heading').hidden=el('pool-details').hidden=page!=='pools';
  el('pool-stamp').hidden=page!=='pools';
  put('pool-title',page==='pools'?'Pool explorer':'Liquidity pools');
  if(hash==='soroban'){filter='all';el('pool-query').value='';renderPools();}
  if(expanded)toggleChart();
  window.scrollTo(0,0);
  draw();
}
function toggleChart(){
  expanded=!expanded;
  el('chart-panel').className='panel chart'+(expanded?' expanded':'');
  el('expand').setAttribute('aria-pressed',String(expanded));
  const label=expanded?'Collapse chart':'Expand chart';
  el('expand').setAttribute('aria-label',label);el('expand').title=label;
  el('expand-symbol').setAttribute('href',expanded?'#i-close':'#i-expand');
  document.body.classList.toggle('zoom',expanded);
  for(const n of document.querySelectorAll('header, .headline, .book, #pool-view, footer'))n.inert=expanded;
  draw();
}
function guide(title,...paragraphs){
  put('guide-title',title);
  el('guide-body').replaceChildren(...paragraphs.map(s=>node('p',s)));
  el('guide').showModal();
}
function movePointer(index){
  if(!points.length)return;
  pointer=Math.max(0,Math.min(points.length-1,index));draw();
}
function hidePointer(){pointer=-1;el('tooltip').hidden=true;draw();}
function setup(){
  el('pair-select').disabled=true;
  el('pair').append(pair([{code:'XLM'},{code:'USDC',issuer:USDC}]));
  on('pair-select','change',()=>choosePair(el('pair-select').value));
  click('auto-toggle',()=>{
    if(!publicReads)return;
    automatic=!automatic;autoError=false;
    nextRefresh=Date.now()+refreshDelay();
    renderClocks();
  });
  on('auto-interval','change',()=>{nextRefresh=Date.now()+refreshDelay();renderClocks();});
  document.addEventListener('visibilitychange',renderClocks);
  window.addEventListener('pagehide',()=>{automatic=false;});
  setInterval(autoTick,1000);
  click('feed-live',beginLive);
  click('feed-saved',useSaved);
  click('load-market',beginLive);
  on('pool-pair-select','change',()=>choosePair(el('pool-pair-select').value));
  click('pool-scope',()=>{pairOnly=!pairOnly;renderPools();});
  setupEfficiency();setupHealth();
  on('planner-form','submit',runPlanner);
  on('planner-objective','change',changeObjective);
  click('planner-read',beginLive);
  click('planner-download',downloadPlanner);
  click('planner-use-reference',()=>{
    if(pairCache){manualReference=false;syncReference();plannerLabels();return;}
    const mid=reports.market?.mid;
    if(!mid)return;
    const parts=String(mid).split('.');
    el('planner-reference').value=parts[0]+(parts[1]?'.'+parts[1].slice(0,12):'');
    invalidatePlanner('Reference updated from the book midpoint. Evaluate again.',true);
  });
  click('planner-watch-toggle',togglePlannerWatch);
  on('planner-watch-interval','change',()=>{plannerWatch.next=Date.now()+plannerWatchDelay();});
  on('planner-pair-select','change',()=>choosePair(el('planner-pair-select').value));
  for(const id of ['planner-budget','planner-reference','planner-trade','planner-limit','planner-aqua',
    'planner-base-balance','planner-base-keep','planner-quote-balance','planner-quote-keep'])
    on(id,'input',()=>{
      if(id==='planner-reference')manualReference=true;
      invalidatePlanner('Scenario changed. Evaluate again.',true);
    });
  for(const k of ['pools','soroban'])click('load-'+k,()=>refresh(k));
  on('account-form','submit',account);
  on('account-address','input',invalidateAccount);
  for(const k of Object.keys(captures))click('download-'+k,()=>download(k));
  for(const n of ranges)click('range-'+n,()=>{range=n;renderSeries();});
  for(const m of modes)click('mode-'+m,()=>{mode=m;renderBook();});
  for(const f of filters)click('filter-'+f,()=>{filter=f;renderPools();});
  on('pool-query','input',renderPools);
  click('help',()=>guide('DepthAtlas on Stellar',
    'Choose a market from the pair list or open it from a pool. Compare exact reserves and reported fees across the sources read.',
    'Start with saved Mainnet data. Read Mainnet updates the selected pair and turns on live reads when switching pairs. Saved data restores the last verified observations and pauses monitoring. Each source has its own clock in Evidence.',
    'Auto refresh is optional, starts paused and skips hidden tabs and other pages. A read error pauses automatic updates. Pool coverage is limited and reserves are not executable quotes.'));
  click('chart-info',()=>guide('Price and volume',
    'The price is the last interval’s volume-weighted average in '+selectedPair.quote.code+' per '+selectedPair.base.code+'. Change compares the first and last averages shown. High and low refer to these averages.',
    'Intervals are 5 minutes for intraday views and 1 hour for 7D. Times are UTC. Bars show '+selectedPair.base.code+' volume, colored by the change from the previous average.',
    reports.history?'Captured '+stamp(reports.history.observed_ms):'Price history unavailable.'));
  click('book-info',()=>guide('Order book',
    'Red rows are asks and green rows are bids. The split view shows five levels per side. Select a single side to inspect up to ten.',
    'Amounts retain raw Horizon units. Totals accumulate from the best level on each side. Shading is relative to that side only. Display values are rounded.',
    'The midpoint is halfway between the best bid and ask. Spread is measured in basis points relative to that midpoint.',
    reports.market?'Captured '+stamp(reports.market.observed_ms):'Book unavailable.'));
  click('close-guide',()=>el('guide').close());
  click('expand',toggleChart);
  click('theme',()=>{
    const light=document.body.classList.toggle('light');
    el('theme-symbol').setAttribute('href',light?'#i-moon':'#i-sun');
    el('theme').setAttribute('aria-label','Switch to '+(light?'dark':'light')+' mode');
    draw();
  });
  on('canvas','pointermove',e=>{
    if(!points.length)return;
    const end=reports.history.ends[range===168?'long':'short'];
    const time=end-range*3600000+e.offsetX/(el('canvas').clientWidth-70)*(range*3600000-(range===168?3600000:300000));
    movePointer(points.reduce((best,p,i)=>Math.abs(p.time-time)<Math.abs(points[best].time-time)?i:best,0));
  });
  on('canvas','pointerleave',hidePointer);on('canvas','blur',hidePointer);
  on('canvas','keydown',e=>{
    if(['ArrowLeft','ArrowRight'].includes(e.key)){
      e.preventDefault();movePointer(pointer<0?points.length-1:pointer+(e.key==='ArrowLeft'?-1:1));
    }
    if(e.key==='Escape')hidePointer();
  });
  window.addEventListener('keydown',e=>{if(e.key==='Escape'&&expanded&&!el('guide').open)toggleChart();});
  window.addEventListener('hashchange',route);
  new ResizeObserver(draw).observe(el('plot'));
  route();
}
async function start(){
  try{
    const s=await request('/api/status');
    if(s.network!=='MAINNET'||s.mode!=='READ_ONLY'||s.wallet_required!==false||s.signing_available!==false||
      s.submission_available!==false||s.execution_authorized!==false||s.testnet_flow_available!==false||
      s.freshness_policy_id!=='quotehive-stellar-freshness-v2'||s.source!==HORIZON)throw new Error();
    plannerV4=s.planner_v4===true;
    efficiencyEnabled=plannerV4&&s.capital_efficiency===true;
    plannerV3=plannerV4||s.planner_v3===true;
    if(plannerV4){
      el('objective-selector').hidden=false;
      el('planner-objective').value='capital';
      describeObjective();
    }
    publicReads=s.public_reads_available!==false;
    el('guide-banner').hidden=s.judge_tour!==true;
    if(s.judge_tour===true){
      el('ds-source').disabled=!s.hosted_history;
      for(const id of (s.hosted_history?['lab-source']:['lab-source','intel-source'])){
        el(id).value='bundle';
        el(id).disabled=true;
      }
      el('ds-trade').value='100';
      if(s.hosted_history){
        el('intel-source').value='history';
      }
      el('nav-account').hidden=true;
    }
    pairCache=s.pair_cache===true&&s.pair_catalog===true;savedMode=pairCache;
    el('feed-strip').hidden=el('pool-scope').hidden=!pairCache;
    healthEnabled=s.liquidity_health===true&&plannerV4&&pairCache;
    el('nav-health').hidden=!healthEnabled;
    put('app-status',s.hosted_history===true?'MAINNET · RECORDED · READ ONLY · No wallet · Freshness v2':publicReads?'MAINNET · READ ONLY · No wallet · Freshness v2':'MAINNET ARCHIVE · OFFLINE · No wallet · Freshness v2');
    el('network').className='network checked';
    if(s.pair_catalog){
      const catalog=await request('/api/pairs');
      if(!Array.isArray(catalog)||!catalog.length||catalog.length>30||
        catalog.some(p=>!/^[-a-z0-9]{1,40}$/.test(p.id)||!p.base||!p.quote)||
        new Set(catalog.map(p=>p.id)).size!==catalog.length)throw new Error('Invalid pair catalog');
      pairCatalog=catalog;
      el('pair-select').replaceChildren(...catalog.map(p=>{
        const option=node('option',p.base.code+' / '+p.quote.code+(p.id==='usdc-usdc'?' · different issuers':''));
        option.value=p.id;return option;
      }));
      for(const key of ['pool-pair-select','planner-pair-select'])el(key).replaceChildren(...catalog.map(p=>{
        const option=node('option',p.base.code+' / '+p.quote.code+(p.id==='usdc-usdc'?' · different issuers':''));
        option.value=p.id;return option;
      }));
    }
    if(pairCache){
      await loadSaved();
    }else if(s.snapshots_available){
      const archive=await request('/api/snapshots').catch(()=>({}));
      for(const kind of Object.keys(remote)){
        try{
          if(!archive[kind])throw new Error('Saved snapshot unavailable. Refresh to read Mainnet.');
          display(kind,archive[kind],true);
        }catch(e){fail(kind,e);}
      }
    }
    if(s.demo_cases_available)renderDemoCases(await request(plannerV4?'/api/demo-scenarios-v4':'/api/demo-scenarios'));
    ready=true;el('load-account').disabled=!publicReads;el('pair-select').disabled=false;
    plannerReady=s.liquidity_planner===true;
    el('planner-pair-select').disabled=!plannerReady;
    el('pool-pair-select').disabled=!pairCache;el('pool-pair-select').value=selectedPair.id;
    put('pair-identities',asset(selectedPair.base)+' / '+asset(selectedPair.quote));
    update('market');update('history');update('pools');
    if(s.strategy_lab===true&&healthEnabled)setupLab();
    if(s.intelligence===true&&lab.enabled)setupIntelligence();
    if(s.decision_dashboard===true&&lab.enabled&&analysisUI.enabled)setupDecisions(s);
    if(healthEnabled&&['#health','#strategy','#decisions',''].includes(window.location.hash))route();
  }catch{
    ready=false;
    put('service-error','Read-only service unavailable. Check the local server and reload.');
    for(const k of ['market','pools','soroban','account'])el('load-'+k).disabled=true;
    for(const id of ['book-empty','plot-empty','pool-empty','stamp'])put(id,'Unavailable');
  }
}
setup();
start();

