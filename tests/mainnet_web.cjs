const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
const {test}=require('node:test');
class Element{constructor(){this.value='';this.hidden=false;this.disabled=false;this.textContent='';this.children=[];this.events={};}append(...n){this.children.push(...n);}replaceChildren(...n){this.children=n;}addEventListener(k,f){this.events[k]=f;}click(){this.events.click?.();}}
Element.prototype.setAttribute=function(key,value){this[key]=value;};
Element.prototype.style={};
const status={network:'MAINNET',mode:'READ_ONLY',wallet_required:false,signing_available:false,submission_available:false,testnet_flow_available:false,
 execution_authorized:false,source:'https://horizon.stellar.org/',freshness_policy_id:'quotehive-stellar-freshness-v2'};
const common={network:'MAINNET',source:'https://horizon.stellar.org/',provenance:'OBSERVED_MAINNET',execution_authorized:false,draft_authorized:false,
 freshness:{policy_id:'quotehive-stellar-freshness-v2'},capture_id:'a'.repeat(64),observed_ms:1700000000000,ledger:{sequence:100,closed_at:'2023-11-14T22:13:20Z'},ledger_age_ms:3600000,ledger_consistency:'CHANGED',blockers:['LEDGER_CHANGED_DURING_READ']};
const market={...common,kind:'MARKET_RESEARCH',base:{code:'XLM',issuer:null},quote:{code:'USDC',issuer:'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN'},best_bid:'0.1',best_ask:'0.11',spread_bps:'952.38',bids:[{price:'0.1',horizon_amount:'100'}],asks:[{price:'0.11',horizon_amount:'200'}]};
const pub='GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN';
const account={...common,kind:'ACCOUNT_RESEARCH',account_id:pub,sequence:'26948883967901701',native_minimum_balance:'1.5',offer_history_complete:true,offer_count:0,offers:[],balances:[{asset:{code:'XLM',issuer:null},balance:'50',selling_liabilities:'0',buying_liabilities:'0'}]};
async function setup(initialStatus=status,snapshots={},demoData=null,cacheData=null,pairList=catalog){const nodes=new Map(),calls=[],timers=[],clock={now:Date.now()};for(const m of fs.readFileSync('web/index.html','utf8').matchAll(/id="([^"]+)"/g)){assert(!nodes.has(m[1]));nodes.set(m[1],new Element());}
 const context=vm.createContext({window:{location:{hash:''},addEventListener(){},scrollTo(){}},ResizeObserver:class{observe(){}},
 Date:class extends Date{static now(){return clock.now;}},setInterval(fn){timers.push(fn);},document:{hidden:false,addEventListener(){},getElementById(id){assert(nodes.has(id),id);return nodes.get(id);},createElement:()=>new Element(),createElementNS:()=>new Element()},Blob,URL,setTimeout,
 fetch:async(path,options)=>{calls.push({path,options});return {ok:true,json:async()=>path.startsWith('/api/pair-cache?')?cacheData:path==='/api/snapshots'?snapshots:['/api/demo-scenarios','/api/demo-scenarios-v4'].includes(path)?demoData:path==='/api/pairs'?pairList:initialStatus};}});
 vm.runInContext(fs.readFileSync('web/radar.js','utf8'),context);vm.runInContext(fs.readFileSync('web/decisions.js','utf8'),context);vm.runInContext(fs.readFileSync('web/planner.js','utf8'),context);vm.runInContext(fs.readFileSync('web/health.js','utf8'),context);vm.runInContext(fs.readFileSync('web/strategy.js','utf8'),context);vm.runInContext(fs.readFileSync('web/intelligence.js','utf8'),context);vm.runInContext(fs.readFileSync('web/mainnet.js','utf8'),context);await new Promise(r=>setImmediate(r));return {nodes,context,calls,timers,clock};}
function texts(n){return [n.textContent,...n.children.flatMap(texts)].join(' ');}
test('Mainnet startup checks only local metadata, requires no wallet and performs no public read',async()=>{const {nodes,calls}=await setup();assert.equal(calls.length,1);assert.equal(calls[0].path,'/api/status');assert.match(nodes.get('app-status').textContent,/MAINNET.*No wallet/);assert(!nodes.has('wallet-connect'));});
test('A real-shaped Mainnet market renders with freshness v2 evidence and original clocks',async()=>{const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>market});await nodes.get('load-market').events.click();assert.equal(nodes.get('best-bid').textContent,'0.1');assert.equal(nodes.get('book-rows').children.length,2);assert.match(texts(nodes.get('market-evidence')),/2023-11-14/);assert.match(texts(nodes.get('market-evidence')),/age is descriptive/);assert.equal(nodes.get('download-market').disabled,false);});
test('Failed refresh clears all prior market values and evidence without fixture fallback',async()=>{const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>market});await nodes.get('load-market').events.click();context.fetch=async()=>({ok:false,json:async()=>({error:'UNAVAILABLE'})});await nodes.get('load-market').events.click();assert.equal(nodes.get('best-bid').textContent,'—');assert.equal(nodes.get('book-rows').children.length,0);assert.equal(nodes.get('download-market').disabled,true);assert.equal(nodes.get('market-evidence').hidden,true);});
test('Testnet, unknown source, missing policy and execution-enabled reports cannot render as Mainnet',async()=>{for(const bad of [{network:'TESTNET'},{source:'https://evil.invalid/'},{provenance:'OBSERVED_TESTNET'},{freshness:{}},{execution_authorized:true}]){const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>({...market,...bad})});await nodes.get('load-market').events.click();assert.equal(nodes.get('best-bid').textContent,'—');assert.equal(nodes.get('download-market').disabled,true);assert.match(nodes.get('market-error').textContent,/scope/);}});
test('Empty Mainnet books stay empty rather than acquiring sample liquidity',async()=>{const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>({...market,bids:[],asks:[],best_bid:null,best_ask:null,spread_bps:null})});await nodes.get('load-market').events.click();assert.equal(nodes.get('book-rows').children.length,0);assert.equal(nodes.get('best-bid').textContent,'—');});
test('Public account sends only an address and preserves int64 sequence text',async()=>{const {nodes,context}=await setup();let sent;nodes.get('account-address').value=pub;context.fetch=async(path,options)=>{sent={path,body:JSON.parse(options.body)};return {ok:true,json:async()=>account};};await nodes.get('account-form').events.submit({preventDefault(){}});assert.equal(sent.path,'/api/account');assert.deepEqual(sent.body,{account_id:pub});assert.match(texts(nodes.get('account-summary')),/26948883967901701/);assert.equal(nodes.get('account-result').hidden,false);});
test('An edited account address discards its late result and download',async()=>{const {nodes,context}=await setup();let resolve;nodes.get('account-address').value=pub;context.fetch=()=>new Promise(r=>resolve=r);const pending=nodes.get('account-form').events.submit({preventDefault(){}});nodes.get('account-address').value='OTHER';nodes.get('account-address').events.input();resolve({ok:true,json:async()=>account});await pending;assert.equal(nodes.get('account-result').hidden,true);assert.equal(nodes.get('download-account').disabled,true);assert.equal(nodes.get('account-evidence').hidden,true);});
test('A mismatched account response cannot be displayed or downloaded',async()=>{const {nodes,context}=await setup();nodes.get('account-address').value=pub;context.fetch=async()=>({ok:true,json:async()=>({...account,account_id:'OTHER'})});await nodes.get('account-form').events.submit({preventDefault(){}});assert.equal(nodes.get('account-result').hidden,true);assert.equal(nodes.get('download-account').disabled,true);});
test('Pool reserves and untrusted strings render as text, with first-20 coverage explicit',async()=>{const {nodes,context}=await setup();const attack='<img onerror=alert(1)>';context.fetch=async()=>({ok:true,json:async()=>({...common,kind:'POOL_RESEARCH',pool_count:1,pools:[{id:attack,fee_bps:30,reserves:[{asset:{code:'XLM',issuer:null},amount:'100'},{asset:{code:'USDC',issuer:pub},amount:'10'}],total_shares:'12',last_modified_ledger:99}]})});await nodes.get('load-pools').events.click();assert.equal(nodes.get('pool-rows').children.length,1);assert.match(texts(nodes.get('pool-rows')),/onerror/);assert.match(nodes.get('pools-status').textContent,/first 20 maximum/);assert.equal(nodes.get('download-pools').disabled,false);});
test('Unavailable read-only service disables Mainnet controls',async()=>{const {nodes}=await setup({...status,submission_available:true});assert.equal(nodes.get('load-market').disabled,true);assert.equal(nodes.get('load-account').disabled,true);});
const dex=JSON.parse(fs.readFileSync('data/mainnet-dex/latest.json','utf8')).analysis;
test('Aquarius and Soroswap archive renders bounded reserves with partial coverage and unknown fee',async()=>{const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>dex});await nodes.get('load-soroban').events.click();assert.equal(nodes.get('soroban-rows').children.length,2);assert.match(texts(nodes.get('soroban-rows')),/Soroswap.*partial/);assert.match(texts(nodes.get('soroban-rows')),/fee: Unknown/);assert.match(texts(nodes.get('soroban-rows')),/stable/);assert.equal(nodes.get('download-soroban').disabled,false);assert.match(nodes.get('soroban-status').textContent,/12 pool reserves/);});
test('Soroban refresh failure clears every prior reserve and evidence without fallback',async()=>{const {nodes,context}=await setup();context.fetch=async()=>({ok:true,json:async()=>dex});await nodes.get('load-soroban').events.click();context.fetch=async()=>({ok:false,json:async()=>({})});await nodes.get('load-soroban').events.click();assert.equal(nodes.get('soroban-rows').children.length,0);assert.equal(nodes.get('download-soroban').disabled,true);assert.equal(nodes.get('soroban-evidence').hidden,true);});
test('Wrong network or unattested venue network cannot be shown as read Mainnet reserves',async()=>{for(const mode of ['network','venue']){const {nodes,context}=await setup();const bad=structuredClone(dex);if(mode==='network')bad.network='TESTNET';else bad.venues[0].network_verified=false;context.fetch=async()=>({ok:true,json:async()=>bad});await nodes.get('load-soroban').events.click();assert.equal(nodes.get('soroban-rows').children.length,0);assert.equal(nodes.get('download-soroban').disabled,true);}});
test('Unavailable Soroban venues do not fabricate zero reserves or report successful pool reads',async()=>{const {nodes,context}=await setup();const unavailable=structuredClone(dex);for(const v of unavailable.venues){v.pools=[];v.state='UNAVAILABLE';v.network_verified=false;}context.fetch=async()=>({ok:true,json:async()=>unavailable});await nodes.get('load-soroban').events.click();assert.match(nodes.get('soroban-status').textContent,/No verified pool reserves/);assert.doesNotMatch(texts(nodes.get('soroban-rows')),/0 XLM/);});
test('Read-only status failure also disables the new Soroban control',async()=>{const {nodes}=await setup({...status,signing_available:true});assert.equal(nodes.get('load-soroban').disabled,true);});
const short=Array.from({length:288},(_,i)=>({time:i*300000,price:(1+i/1000).toFixed(7),trades:1,volume:'20'}));
const historyReport={...common,kind:'HISTORY_RESEARCH',base:market.base,quote:market.quote,ledger:null,
 ledgers:[98,100],series:{short,long:[{time:0,price:'1.1234567',trades:20,volume:'10'}]},ends:{short:86400000,long:3600000}};
const nativeReport={...common,kind:'POOL_RESEARCH',pools:[],pool_count:0};
test('Startup only replays pinned local snapshots, labels them and excludes accounts',async()=>{
 const {nodes,calls,context}=await setup({...status,snapshots_available:true},
   {market,history:historyReport,pools:nativeReport,soroban:dex,account});
 assert.deepEqual(calls.map(c=>c.path),['/api/status','/api/snapshots']);
 assert.match(nodes.get('stamp').textContent,/Saved snapshot/);
 assert.match(nodes.get('pool-stamp').textContent,/Soroban .*Saved/);
 assert.equal(nodes.get('pool-list').children.length,12);
 assert.equal(nodes.get('account-summary').children.length,0);
 context.fetch=async()=>({ok:false,json:async()=>({})});
 await nodes.get('load-market').events.click();
 assert.equal(nodes.get('price').textContent,'—');
 assert.equal(nodes.get('pool-list').children.length,0);
 assert.equal(nodes.get('book-rows').children.length,0);
 assert.doesNotMatch(nodes.get('stamp').textContent,/Saved/);
});
function respond(path){
 return {ok:true,json:async()=>({'/api/market':market,'/api/history':historyReport,'/api/soroban-pools':dex,'/api/pools':nativeReport})[path]};
}
test('Market refresh reads four separate sources without any account request',async()=>{
 const {nodes,context}=await setup();const paths=[];
 context.fetch=async path=>{paths.push(path);return respond(path);};
 await nodes.get('load-market').events.click();
 assert.deepEqual(paths.sort(),['/api/history','/api/market','/api/pools','/api/soroban-pools']);
 assert.equal(nodes.get('price').textContent,'1.2870000');
 assert.equal(nodes.get('book-rows').children.length,2);
 assert.equal(nodes.get('pool-list').children.length,12);
 assert.match(nodes.get('stamp').textContent,/Snapshot/);
});
test('Range switches use captured buckets and flag partial history',async()=>{
 const {nodes,context,calls}=await setup();context.fetch=async p=>respond(p);
 await nodes.get('load-market').events.click();
 for(const h of [1,6,12,24]){
   nodes.get('range-'+h).click();assert.equal(nodes.get('trades').textContent,String(12*h));
 }
 nodes.get('range-168').click();assert.equal(nodes.get('change').textContent,'Partial');
 assert.equal(nodes.get('price').textContent,'1.1234567');
 assert.equal(calls.length,1);
});
test('Chart failures clear old values, including when a wrong issuer or book is returned',async()=>{
 const {nodes,context}=await setup();
 for(const bad of [market,{...historyReport,quote:{code:'USDC',issuer:'OTHER'}},{...historyReport,network:'TESTNET'}]){
  context.fetch=async p=>respond(p);await nodes.get('load-market').events.click();
  context.fetch=async p=>p==='/api/history'?{ok:true,json:async()=>bad}:respond(p);
  await nodes.get('load-market').events.click();
  assert.equal(nodes.get('price').textContent,'—');assert(nodes.get('download-history').disabled);
  assert.equal(nodes.get('best-bid').textContent,'0.1');
 }
});
test('Venue and exact issuer filtering stay local and restore rows',async()=>{
 const {nodes,context}=await setup();context.fetch=async path=>respond(path);
 await nodes.get('load-soroban').events.click();
 context.fetch=()=>assert.fail('Unexpected external read');
 nodes.get('filter-soroswap').click();assert.equal(nodes.get('pool-list').children.length,2);
 const search=nodes.get('pool-query');search.value='XLM';search.events.input();
 assert.equal(nodes.get('pool-list').children.length,1);
 search.value='ZZZ';search.events.input();assert.equal(nodes.get('pool-empty').hidden,false);
 nodes.get('filter-all').click();search.value=pub;search.events.input();
 assert(nodes.get('pool-list').children.length>1);
 search.value='';search.events.input();assert.equal(nodes.get('pool-list').children.length,12);
});
test('Order book switches sides and bounds split view to five per side',async()=>{
 const {nodes,context}=await setup();
 const deep={...market,bids:Array(10).fill(market.bids[0]),asks:Array(10).fill(market.asks[0])};
 context.fetch=async p=>p==='/api/market'?{ok:true,json:async()=>deep}:respond(p);
 await nodes.get('load-market').events.click();
 const rows=nodes.get('book-rows');assert.equal(rows.children.length,10);
 for(const side of ['bids','asks']){
   nodes.get('mode-'+side).click();
   assert.equal(rows.children.length,10);assert(rows.children.every(r=>r.className.endsWith(side)));
 }
});
test('Disabled status blocks handlers even when explicitly invoked',async()=>{
 const {nodes,calls}=await setup({...status,execution_authorized:true});
 await nodes.get('load-market').events.click();await nodes.get('load-soroban').events.click();
 assert.equal(calls.length,1);assert(nodes.get('load-market').disabled);
});
test('Invalid public account format is rejected before sending a request',async()=>{
 const {nodes,calls}=await setup();
 nodes.get('account-address').value='invalid';
 await nodes.get('account-form').events.submit({preventDefault(){}});
 assert.equal(calls.length,1);assert.match(nodes.get('account-error').textContent,/56-character/);
});

const catalog=[
 {id:'xlm-usdc',base:market.base,quote:market.quote},
 {id:'xlm-aqua',base:market.base,quote:{code:'AQUA',issuer:'GBNZILSTVQZ4R7IKQDGHYGY2QXL5QOFJYQMXPKWRRM5PAV7Y4M67AQUA'}},
 {id:'aqua-usdc',base:{code:'AQUA',issuer:'GBNZILSTVQZ4R7IKQDGHYGY2QXL5QOFJYQMXPKWRRM5PAV7Y4M67AQUA'},quote:market.quote},
 {id:'usdc-usdc',base:market.quote,quote:{code:'USDC',issuer:'GCBYVQH3RZ4JDVFMNWETE3J6U3AW6NNGTIWNVJHNQIIEGQR4K7PLUSDC'}}
];
const settle=()=>new Promise(r=>setImmediate(r));
function pairResponse(path,id){
 const current=catalog.find(p=>p.id===id);
 if(path.startsWith('/api/market'))return {...market,base:current.base,quote:current.quote};
 if(path.startsWith('/api/history'))return {...historyReport,base:current.base,quote:current.quote};
 if(path.startsWith('/api/pools'))return nativeReport;
 return dex;
}
test('Pair selection updates units, exact identities and bounded requests',async()=>{
 const {nodes,context}=await setup({...status,pair_catalog:true});const calls=[];
 context.fetch=async path=>{calls.push(path);return {ok:true,json:async()=>pairResponse(path,'xlm-aqua')};};
 nodes.get('pair-select').value='xlm-aqua';nodes.get('pair-select').events.change();await settle();
 assert.equal(nodes.get('market-title').textContent,'XLM / AQUA');
 assert.equal(nodes.get('quote-unit').textContent,'AQUA');
 assert.match(nodes.get('pair-identities').textContent,/GBNZ/);
 assert.equal(nodes.get('best-bid').textContent,'0.1');
 assert(calls.includes('/api/history?pair=xlm-aqua'));
 assert(calls.includes('/api/market?pair=xlm-aqua'));
 assert(calls.includes('/api/pools?pair=xlm-aqua'));
 assert.equal(nodes.get('comparison-rows').children.length,2);
});
test('Comparison normalizes reversed reserves and never matches same ticker with another issuer',async()=>{
 const {nodes,context}=await setup({...status,pair_catalog:true});
 const modified=structuredClone(dex);
 for(const v of modified.venues)for(const p of v.pools)p.reserves.reverse();
 context.fetch=async path=>path==='/api/soroban-pools'?{ok:true,json:async()=>modified}:respond(path);
 await nodes.get('load-market').events.click();
 let rows=nodes.get('comparison-rows').children;
 assert.equal(rows.length,2);
 assert(rows.every(row=>row.children[3].textContent.endsWith(' XLM')));
 assert(rows.every(row=>row.children[4].textContent.endsWith(' USDC')));
 assert.match(rows.map(texts).join(" "),/Unknown/);
 nodes.get('pair-select').value='usdc-usdc';nodes.get('pair-select').events.change();await settle();
 rows=nodes.get('comparison-rows').children;
 assert.equal(rows.length,1);
 assert.match(rows.map(texts).join(" "),/GCBYVQH/);
});
test('Pair switch discards a late response and reads the latest selection',async()=>{
 const {nodes,context}=await setup({...status,pair_catalog:true});
 let resolve;
 context.fetch=()=>new Promise(r=>resolve=r);
 const pending=nodes.get('source-clocks').children[1].children[0].events.click();
 nodes.get('pair-select').value='xlm-aqua';nodes.get('pair-select').events.change();
 context.fetch=async path=>({ok:true,json:async()=>pairResponse(path,'xlm-aqua')});
 resolve({ok:true,json:async()=>market});await pending;await settle();
 assert.equal(nodes.get('market-title').textContent,'XLM / AQUA');
 assert.equal(nodes.get('best-bid').textContent,'0.1');
 assert.match(texts(nodes.get('market-evidence')),/AQUA/);
 assert.doesNotMatch(nodes.get('market-error').textContent,/mismatch/);
});
test('Auto refresh starts off, honors interval, skips hidden tabs and pauses on errors',async()=>{
 const {nodes,context,calls,timers,clock}=await setup();
 let publicReads=0;
 context.fetch=async path=>{publicReads++;return respond(path);};
 await timers[0]();assert.equal(publicReads,0);
 nodes.get('auto-interval').value='60';nodes.get('auto-toggle').click();
 clock.now+=59000;await timers[0]();assert.equal(publicReads,0);
 clock.now+=1000;context.document.hidden=true;await timers[0]();assert.equal(publicReads,0);
 context.document.hidden=false;await timers[0]();assert.equal(publicReads,4);
 await timers[0]();assert.equal(publicReads,4);
 context.window.location.hash='#account';clock.now+=60000;await timers[0]();assert.equal(publicReads,4);
 context.window.location.hash='#market';
 context.fetch=async()=>{publicReads++;return {ok:false,json:async()=>({})};};
 await timers[0]();assert.equal(publicReads,8);
 assert.equal(nodes.get('auto-toggle')['aria-pressed'],'false');
 assert.match(nodes.get('auto-status').textContent,/Paused after/);
 clock.now+=600000;await timers[0]();assert.equal(publicReads,8);
 assert(calls.every(c=>!c.path.includes('account')));
});
test('Pausing during an active automatic read prevents the next read',async()=>{
 const {nodes,context,timers,clock}=await setup();const resolves=[];let count=0;
 context.fetch=()=>{count++;return new Promise(resolve=>resolves.push(resolve));};
 nodes.get('auto-toggle').click();clock.now+=60000;
 const pending=timers[0]();assert.equal(count,4);
 nodes.get('auto-toggle').click();
 for(let i=0;i<resolves.length;i++)resolves[i](respond(['/api/market','/api/history','/api/pools','/api/soroban-pools'][i]));
 await pending;clock.now+=600000;await timers[0]();
 assert.equal(count,4);assert.equal(nodes.get('auto-status').textContent,'Paused');
});
const planFixture=JSON.parse(fs.readFileSync('tests/fixtures/liquidity_plan_v2.json','utf8'));
async function plannerSetup(){
 const app=await setup({...status,liquidity_planner:true});
 const {nodes,context}=app;
 context.fetch=async path=>respond(path);
 await nodes.get('load-market').events.click();
 for(const [id,key] of [['planner-budget','budget_quote'],['planner-reference','reference_price'],['planner-trade','trade_quote'],['planner-limit','max_shortfall_bps']])
  nodes.get(id).value=planFixture.params[key];
 nodes.get('planner-aqua').checked=false;
 for(const side of ['base','quote'])for(const field of ['balance','keep'])nodes.get('planner-'+side+'-'+field).value=planFixture.params.inventory[side+'_'+field];
 return app;
}
function planningResponse(body,overrides={}){
 const params=JSON.parse(body),r=structuredClone(planFixture);
 const originalPool=r.params.pool_capture_id,originalSoro=r.params.soroban_capture_id;
 r.params=params;
 for(const s of r.sources)s.capture_id=s.capture_id===originalPool?params.pool_capture_id:params.soroban_capture_id;
 return {...r,...overrides};
}
test('Planner submits only scenario parameters and capture IDs to a local offline endpoint',async()=>{
 const {nodes,context}=await plannerSetup();let sent;
 context.fetch=async(path,options)=>{
  sent={path,params:JSON.parse(options.body)};
  return {ok:true,json:async()=>planningResponse(options.body)};
 };
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 assert.equal(sent.path,'/api/liquidity-plan');
 assert.deepEqual(Object.keys(sent.params).sort(),Object.keys(planFixture.params).sort());
 assert.equal(sent.params.include_aquarius,false);
 assert.equal(nodes.get('planner-result').hidden,false);
 assert.equal(nodes.get('planner-download').disabled,false);
 assert.equal(nodes.get('planner-stress').children.length,6);
 assert.match(texts(nodes.get('planner-evidence')),/No future volume/);
 assert.match(nodes.get('planner-status').textContent,/No funded grid allocation/);
});
test('A plan for another pair or with execution authority cannot render',async()=>{
 for(const change of [{pair_id:'xlm-aqua'},{execution_authorized:true},{llm_used:true},{claim_status:'VERIFIED'}]){
  const {nodes,context}=await plannerSetup();
  context.fetch=async(path,options)=>({ok:true,json:async()=>planningResponse(options.body,change)});
  await nodes.get('planner-form').events.submit({preventDefault(){}});
  assert.equal(nodes.get('planner-result').hidden,true);
  assert.equal(nodes.get('planner-download').disabled,true);
  assert.match(nodes.get('planner-error').textContent,/did not match/);
 }
});
test('Scenario edits invalidate a pending plan and prevent monitoring a stale result',async()=>{
 const {nodes,context}=await plannerSetup();let resolve,body;
 context.fetch=async(path,options)=>{body=options.body;return new Promise(r=>resolve=r);};
 const pending=nodes.get('planner-form').events.submit({preventDefault(){}});
 nodes.get('planner-budget').value='2';nodes.get('planner-budget').events.input();
 resolve({ok:true,json:async()=>planningResponse(body)});await pending;
 assert.equal(nodes.get('planner-result').hidden,true);
 assert.equal(nodes.get('planner-watch-toggle').disabled,true);
 assert.equal(nodes.get('planner-download').disabled,true);
});
test('Refreshing pool inputs invalidates the displayed plan',async()=>{
 const {nodes,context}=await plannerSetup();
 context.fetch=async(path,options)=>({ok:true,json:async()=>planningResponse(options.body)});
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 context.fetch=async path=>respond(path);
 await nodes.get('load-pools').events.click();
 assert.equal(nodes.get('planner-result').hidden,true);
 assert.equal(nodes.get('planner-download').disabled,true);
});
test('Monitoring checks only pool reads and the local model and pauses on input changes',async()=>{
 const {nodes,context,timers,clock}=await plannerSetup();const paths=[];
 context.fetch=async(path,options)=>options?{ok:true,json:async()=>planningResponse(options.body)}:respond(path);
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 context.window.location.hash='#planner';
 nodes.get('planner-watch-interval').value='60';
 nodes.get('planner-watch-toggle').click();
 context.fetch=async(path,options)=>{
  paths.push(path);
  return options?{ok:true,json:async()=>planningResponse(options.body)}:respond(path);
 };
 await timers[0]();assert.equal(paths.length,0);
 clock.now+=60000;await timers[0]();
 assert.deepEqual(paths,['/api/pools','/api/soroban-pools','/api/liquidity-plan']);
 assert.match(nodes.get('planner-watch-status').textContent,/ALERT/);
 assert.equal(nodes.get('planner-watch-toggle')['aria-pressed'],'true');
 nodes.get('planner-limit').events.input();clock.now+=60000;await timers[0]();
 assert.equal(paths.length,3);
 assert.equal(nodes.get('planner-watch-toggle')['aria-pressed'],'false');
});
test('A failed pool read pauses monitoring without automatic retry or a false healthy alert',async()=>{
 const {nodes,context,timers,clock}=await plannerSetup();
 context.fetch=async(path,options)=>({ok:true,json:async()=>planningResponse(options.body)});
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 context.window.location.hash='#planner';nodes.get('planner-watch-toggle').click();
 let calls=0;
 context.fetch=async()=>{calls++;return {ok:false,json:async()=>({})};};
 clock.now+=120000;await timers[0]();
 assert.equal(calls,2);
 assert.equal(nodes.get('planner-watch-toggle')['aria-pressed'],'false');
 assert.match(nodes.get('planner-watch-status').textContent,/Paused after/);
 clock.now+=120000;await timers[0]();assert.equal(calls,2);
});
test('Inventory edits invalidate pending plans and disable stale downloads',async()=>{
 const {nodes,context}=await plannerSetup();let resolve,body;
 context.fetch=async(path,options)=>{body=options.body;return new Promise(r=>resolve=r);};
 const pending=nodes.get('planner-form').events.submit({preventDefault(){}});
 nodes.get('planner-base-keep').value='500000';nodes.get('planner-base-keep').events.input();
 resolve({ok:true,json:async()=>planningResponse(body)});await pending;
 assert.equal(nodes.get('planner-result').hidden,true);
 assert(nodes.get('planner-download').disabled);
});
test('A response with altered inventory or legacy engine is rejected',async()=>{
 for(const mode of ['inventory','legacy']){
  const {nodes,context}=await plannerSetup();
  context.fetch=async(path,options)=>{
   const r=planningResponse(options.body);
   if(mode==='inventory')r.params.inventory.base_balance='999999999';
   else r.engine_version='quotehive-liquidity-planner-v1';
   return {ok:true,json:async()=>r};
  };
  await nodes.get('planner-form').events.submit({preventDefault(){}});
  assert(nodes.get('planner-result').hidden);
  assert.match(nodes.get('planner-error').textContent,/did not match/);
 }
});
test('Pool cap is sent explicitly and an edit invalidates its plan',async()=>{
 const {nodes,context}=await plannerSetup();
 const pool={id:'b'.repeat(64),type:'constant_product',fee_bps:30,reserves:[
  {asset:market.base,amount:'100'},{asset:market.quote,amount:'10'}],total_shares:'1',last_modified_ledger:99};
 context.fetch=async()=>({ok:true,json:async()=>({...nativeReport,pools:[pool],pool_count:1})});
 await nodes.get('load-pools').events.click();
 const cap=nodes.get('planner-pool-caps').children[0].children[1];
 cap.value='0';cap.events.input();
 let sent;
 context.fetch=async(path,options)=>{sent=JSON.parse(options.body);return {ok:true,json:async()=>planningResponse(options.body)};};
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 assert.deepEqual(sent.pool_limits,[{id:pool.id,max_quote_value:'0'}]);
 cap.value='10';cap.events.input();
 assert(nodes.get('planner-result').hidden);
 assert(nodes.get('planner-download').disabled);
});
test('Planner separates funded result from budget-only missing-token comparison',async()=>{
 const {nodes,context}=await plannerSetup();
 context.fetch=async(path,options)=>({ok:true,json:async()=>{
  const r=planningResponse(options.body);
  r.unconstrained_comparison.missing_base='123.0000000';
  return r;
 }});
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 assert.match(texts(nodes.get('planner-gaps')),/123.0000000/);
 assert.match(nodes.get('planner-comparison').textContent,/not the funded recommendation/);
 assert.match(texts(nodes.get('planner-funding')),/retained minimum/);
});
test('Caps outside the selected model are disabled and excluded from the request',async()=>{
 const {nodes,context}=await plannerSetup();
 nodes.get('planner-aqua').checked=true;nodes.get('planner-aqua').events.input();
 context.fetch=async path=>respond(path);
 await nodes.get('load-soroban').events.click();
 const cap=nodes.get('planner-pool-caps').children[0].children[1];
 cap.value='invalid';
 nodes.get('planner-aqua').checked=false;nodes.get('planner-aqua').events.input();
 assert(cap.disabled);
 let sent;
 context.fetch=async(path,options)=>{sent=JSON.parse(options.body);return {ok:true,json:async()=>planningResponse(options.body)};};
 await nodes.get('planner-form').events.submit({preventDefault(){}});
 assert.deepEqual(sent.pool_limits,[]);
});
test('Same-code inventory inputs retain distinct issuers and pair switches reset holdings',async()=>{
 const {nodes,context}=await setup({...status,liquidity_planner:true,pair_catalog:true});
 nodes.get('planner-base-balance').value='99';
 context.fetch=async path=>({ok:true,json:async()=>pairResponse(path,'usdc-usdc')});
 nodes.get('pair-select').value='usdc-usdc';nodes.get('pair-select').events.change();await settle();
 assert.match(nodes.get('planner-base-balance-label').textContent,/GA5ZS/);
 assert.match(nodes.get('planner-quote-balance-label').textContent,/GCBYV/);
 assert.notEqual(nodes.get('planner-base-balance-label').textContent,nodes.get('planner-quote-balance-label').textContent);
 assert.equal(nodes.get('planner-base-balance').value,'0');
 assert.match(nodes.get('planner-inventory-identity').textContent,/GA5Z.*GCBYV/);
});

const demoFixture=JSON.parse(fs.readFileSync('tests/fixtures/offline_demo.json','utf8'));
async function offlineSetup(){
 const result=await setup({...status,public_reads_available:false,liquidity_planner:true,snapshots_available:true,
  demo_cases_available:true,planner_v3:true},demoFixture.snapshots,demoFixture.cases);
 result.nodes.get('planner-watch-interval').value='120';return result;
}
test('Offline status disables every feed/account/polling path even with direct handlers',async()=>{
 const {nodes,context,calls,timers}=await offlineSetup();
 assert.match(nodes.get('app-status').textContent,/MAINNET ARCHIVE.*OFFLINE/);
 for(const id of ['load-market','load-pools','load-soroban','load-account','auto-toggle','planner-read','planner-watch-toggle'])assert(nodes.get(id).disabled,id);
 context.fetch=()=>assert.fail('Offline UI attempted a request');
 await nodes.get('load-market').events.click();await nodes.get('load-pools').events.click();
 await nodes.get('load-soroban').events.click();await nodes.get('account-form').events.submit({preventDefault(){}});
 nodes.get('auto-toggle').events.click();nodes.get('planner-watch-toggle').events.click();
 for(const tick of timers)await tick();
 assert.deepEqual(calls.map(c=>c.path),['/api/status','/api/snapshots','/api/demo-scenarios']);
});
test('All three demo buttons reproduce their reference without public reads and edits clear confirmation',async()=>{
 const {nodes,context}=await offlineSetup();const paths=[];
 context.fetch=async(path,options)=>{
  paths.push(path);
  if(path==='/api/snapshots')return {ok:true,json:async()=>demoFixture.snapshots};
  assert.equal(path,'/api/liquidity-plan-v3');const params=JSON.parse(options.body);
  const i=demoFixture.cases.cases.findIndex(c=>c.params.inventory.base_balance===params.inventory.base_balance&&c.params.pool_limits.length===params.pool_limits.length);
  assert(i>=0);assert.deepEqual(params,demoFixture.cases.cases[i].params);
  return {ok:true,json:async()=>structuredClone(demoFixture.reports[i])};
 };
 for(const button of nodes.get('demo-cases').children){
  await button.events.click();assert.match(nodes.get('demo-description').textContent,/Reproduced reference plan/);
  assert.equal(nodes.get('planner-result').hidden,false);assert.equal(nodes.get('planner-download').disabled,false);
  assert.equal(nodes.get('risk-section').hidden,false);
  assert.equal(nodes.get('history-replay').children.length,6);
  assert.equal(nodes.get('capital-curve').children.length,101);
  assert.match(texts(nodes.get('risk-values')),/HHI/);
  assert.match(nodes.get('price-risk').textContent,/168.168/);
 }
 assert.equal(paths.length,6);assert(nodes.get('planner-watch-toggle').disabled);
 nodes.get('planner-base-balance').value='1';nodes.get('planner-base-balance').events.input();
 assert(nodes.get('planner-download').disabled);assert.doesNotMatch(nodes.get('demo-description').textContent,/Reproduced/);
});
test('Demo mismatch invalidates download and pending example blocks duplicate loads/evaluation',async()=>{
 const {nodes,context}=await offlineSetup();let release;const pending=new Promise(r=>release=r);let count=0;
 context.fetch=async path=>{count++;if(path==='/api/snapshots'){await pending;return {ok:true,json:async()=>demoFixture.snapshots};}
  return {ok:true,json:async()=>({...structuredClone(demoFixture.reports[0]),plan_id:'f'.repeat(64)})};};
 const task=nodes.get('demo-cases').children[0].events.click();
 assert(nodes.get('planner-run').disabled);assert(nodes.get('demo-cases').children.every(b=>b.disabled));
 await nodes.get('demo-cases').children[1].events.click();assert.equal(count,1);
 release();await task;assert.match(nodes.get('demo-description').textContent,/replay mismatch/);
 assert(nodes.get('planner-download').disabled);assert(nodes.get('planner-result').hidden);
});

test('V3 refuses a stale engine and a plan missing risk evidence',async()=>{
 for(const changes of [{engine_version:'quotehive-liquidity-planner-v2'},{risk:null},{history:null}]){
  const {nodes,context}=await offlineSetup();
  context.fetch=async path=>({ok:true,json:async()=>path==='/api/snapshots'?demoFixture.snapshots:
   {...structuredClone(demoFixture.reports[1]),...changes}});
  await nodes.get('demo-cases').children[1].events.click();
  assert(nodes.get('planner-download').disabled);
  assert(nodes.get('planner-result').hidden);
  assert.match(nodes.get('planner-error').textContent,/did not match/);
 }
});
test('Invalid archive removes historical comparison while retaining the independent current result',async()=>{
 const {nodes,context}=await offlineSetup();
 context.fetch=async path=>({ok:true,json:async()=>path==='/api/snapshots'?demoFixture.snapshots:
  {...structuredClone(demoFixture.reports[1]),history:{state:'ARCHIVE_INVALID'}}});
 await nodes.get('demo-cases').children[1].events.click();
 assert.match(nodes.get('history-summary').textContent,/verification failed/);
 assert(nodes.get('history-detail').hidden);
 assert.equal(nodes.get('planner-download').disabled,false);
});


const v4Fixture=JSON.parse(fs.readFileSync('tests/fixtures/objectives.json','utf8'));
async function objectiveSetup(){
 const app=await setup({...status,public_reads_available:false,liquidity_planner:true,snapshots_available:true,
  demo_cases_available:true,planner_v3:true,planner_v4:true},demoFixture.snapshots,v4Fixture.cases);
 app.context.fetch=async(path,options)=>{
  if(path==='/api/snapshots')return {ok:true,json:async()=>demoFixture.snapshots};
  assert.equal(path,'/api/liquidity-plan-v4');
  const params=JSON.parse(options.body);
  const report=v4Fixture.reports[params.objective];
  assert.deepEqual(params,report.params);
  return {ok:true,json:async()=>structuredClone(report)};
 };
 return app;
}
test('Switching priorities reuses holdings, displays both scores and exports the selected plan',async()=>{
 const {nodes,context}=await objectiveSetup();
 assert.equal(nodes.get('planner-objective').value,'capital');
 assert.equal(nodes.get('objective-selector').hidden,false);
 await nodes.get('demo-cases').children[1].events.click();
 assert.match(nodes.get('planner-status').textContent,/Target met across 4/);
 assert.match(texts(nodes.get('objective-rows')),/45,000.*69.5969.*80,000.*68.9411/);
 assert.equal(nodes.get('planner-used').textContent,'45,000.00');
 const selector=nodes.get('planner-objective');selector.value='robust';
 const pending=selector.events.change();
 assert(nodes.get('planner-download').disabled);
 await pending;
 assert.match(nodes.get('planner-status').textContent,/No funded grid plan.*6/);
 assert.match(nodes.get('objective-delta').textContent,/35,000.*0.6558/);
 assert.equal(nodes.get('planner-used').textContent,'80,000.00');
 assert.equal(nodes.get('planner-stress').children.length,8);
 assert.match(nodes.get('history-summary').textContent,/0\/6.*1\/6/);
 assert(nodes.get('planner-watch-toggle').disabled);
 let blob;
 context.URL={createObjectURL(b){blob=b;return 'blob:local';},revokeObjectURL(){}};
 nodes.get('planner-download').click();
 assert.deepEqual(JSON.parse(await blob.text()),v4Fixture.reports.robust);
 await nodes.get('demo-cases').children[1].events.click();
 assert.match(nodes.get('demo-description').textContent,/Reproduced reference plan d8ac69139dcd/);
 selector.value='capital';await selector.events.change();
 assert.equal(nodes.get('planner-stress').children.length,6);
});
test('A pending volatility response is discarded after switching back to capital',async()=>{
 const {nodes,context}=await objectiveSetup();
 await nodes.get('demo-cases').children[1].events.click();
 let finish;
 context.fetch=()=>new Promise(resolve=>finish=resolve);
 const selector=nodes.get('planner-objective');selector.value='robust';
 const pending=selector.events.change();
 selector.value='capital';selector.events.change();
 finish({ok:true,json:async()=>v4Fixture.reports.robust});
 await pending;
 assert(nodes.get('planner-result').hidden);
 assert(nodes.get('planner-download').disabled);
});
test('Reject missing, mismatched or stale objective evidence',async()=>{
 for(const mutate of [r=>r.objective='robust',r=>delete r.objective_comparison.robust,
   r=>r.objective_comparison.robust.stressed_worst_bps=null,
   r=>r.objective_comparison.robust.spent_quote_value='NaN',
   r=>r.objective_comparison.robust.stressed_worst_bps='90.0000000',
   r=>r.required_scenarios.pop(),r=>r.objective_comparison.capital.standard_target_met=false,
   r=>r.engine_version='quotehive-liquidity-planner-v3']){
  const {nodes,context}=await objectiveSetup();
  const response=structuredClone(v4Fixture.reports.capital);
  mutate(response);
  context.fetch=async path=>({ok:true,json:async()=>path==='/api/snapshots'?demoFixture.snapshots:response});
  await nodes.get('demo-cases').children[1].events.click();
  assert.match(nodes.get('planner-error').textContent,/did not match/);
  assert(nodes.get('planner-download').disabled);
 }
});


const cacheStatus={...status,liquidity_planner:true,pair_catalog:true,pair_cache:true,snapshots_available:true};
function cacheFixture(id='xlm-usdc'){
 const pair=catalog.find(p=>p.id===id);
 return {pair_id:id,network:'MAINNET',execution_authorized:false,network_called:false,mode:'SAVED',
  sources:{history:pairResponse('/api/history',id),market:{...pairResponse('/api/market',id),mid:'1.23456789012345'},
  pools:{...nativeReport,pool_count:1,pools:[{id:'a'.repeat(64),type:'constant_product',fee_bps:30,total_shares:'10',total_trustlines:1,
   reserves:[{asset:pair.base,amount:'100'},{asset:pair.quote,amount:'125'}]}]},soroban:dex}};
}
const cachedReply=id=>({ok:true,json:async()=>cacheFixture(id)});
test('Saved pair selection synchronizes all views without a public read and resets stale assumptions',async()=>{
 const {nodes,context,calls}=await setup({...cacheStatus,public_reads_available:false},{},null,cacheFixture());
 assert.equal(nodes.get('planner-reference').value,'1.234567890123');
 assert.equal(nodes.get('feed-live').disabled,true);
 assert.match(nodes.get('feed-summary').textContent,/Saved data.*4\/4.*Offline/);
 assert.deepEqual(calls.map(r=>r.path),['/api/status','/api/pairs','/api/pair-cache?pair=xlm-usdc']);
 const paths=[];
 context.fetch=async path=>{paths.push(path);return cachedReply(path.split('=')[1]);};
 for(const [source,id] of [['pool-pair-select','xlm-aqua'],['planner-pair-select','usdc-usdc'],['pair-select','aqua-usdc']]){
  nodes.get('planner-base-balance').value='900';
  nodes.get('planner-reference').value='27';nodes.get('planner-reference').events.input();
  nodes.get(source).value=id;await nodes.get(source).events.change();
  for(const k of ['pool-pair-select','planner-pair-select','pair-select'])assert.equal(nodes.get(k).value,id);
  assert.equal(nodes.get('planner-base-balance').value,'0');
  assert.equal(nodes.get('planner-reference').value,'1.234567890123');
  assert.equal(nodes.get('pool-list').children.length,nodes.get('comparison-rows').children.length);
  assert.equal(nodes.get('best-bid').textContent,'0.1');
  assert.equal(nodes.get('price').textContent,'1.2870000');
  assert.match(nodes.get('chart-coverage').textContent,/288 \/ 288/);
  assert.equal(nodes.get('planner-download').disabled,true);
 }
 await nodes.get('feed-live').events.click();
 assert.deepEqual(paths,['/api/pair-cache?pair=xlm-aqua','/api/pair-cache?pair=usdc-usdc','/api/pair-cache?pair=aqua-usdc']);
});
test('Cache response scope rejects incorrect network, issuer, pair and permissions',async()=>{
 for(const change of [r=>r.network_called=true,r=>r.execution_authorized=true,r=>r.pair_id='usdc-usdc',
  r=>r.network='TESTNET',r=>r.mode='LIVE']){
  const snapshot=cacheFixture();change(snapshot);
  const {nodes}=await setup(cacheStatus,{},null,snapshot);
  assert.equal(nodes.get('download-market').disabled,true);
  assert.equal(nodes.get('planner-run').disabled,true);
  assert.equal(nodes.get('pool-list').children.length,0);
 }
 const data=cacheFixture();data.sources.history={...historyReport,quote:{...market.quote,issuer:'OTHER'}};
 const {nodes}=await setup(cacheStatus,{},null,data);
 assert.equal(nodes.get('price').textContent,'—');
 assert.match(nodes.get('history-error').textContent,/mismatch/);
 assert.equal(nodes.get('best-bid').textContent,'0.1');
});
test('Latest pending cache pair wins, including switching back to the original pair',async()=>{
 const {nodes,context}=await setup(cacheStatus,{},null,cacheFixture());
 const select=nodes.get('pair-select');let release;
 context.fetch=()=>new Promise(resolve=>release=resolve);
 select.value='aqua-usdc';const loading=select.events.change();
 assert.equal(nodes.get('planner-run').disabled,true);
 select.value='usdc-usdc';select.events.change();
 select.value='xlm-usdc';select.events.change();
 context.fetch=async()=>cachedReply('xlm-usdc');
 release(cachedReply('aqua-usdc'));await loading;await settle();
 assert.equal(nodes.get('market-title').textContent,'XLM / USDC');
 assert.equal(nodes.get('price').textContent,'1.2870000');
 assert.equal(nodes.get('planner-run').disabled,false);
 assert.doesNotMatch(texts(nodes.get('market-evidence')),/AQUA/);
});
test('Empty trade windows, missing quotes, sparse data and manual reference remain distinct',async()=>{
 const data=cacheFixture();data.sources.market.mid=null;
 data.sources.history={...historyReport,series:{short:short.slice(0,1),long:[]}};
 const {nodes,context}=await setup(cacheStatus,{},null,data);
 assert.match(nodes.get('planner-reference-hint').textContent,/5m VWAP/);
 assert.equal(nodes.get('planner-reference').value,'1.0000000');
 nodes.get('range-1').click();assert.match(nodes.get('plot-empty').textContent,/No reported trades/);
 nodes.get('range-24').click();assert.match(nodes.get('chart-coverage').textContent,/Gaps left blank/);
 nodes.get('planner-reference').value='5';nodes.get('planner-reference').events.input();
 context.fetch=async()=>cachedReply('xlm-usdc');
 await nodes.get('feed-saved').events.click();
 assert.equal(nodes.get('planner-reference').value,'5');
 nodes.get('planner-use-reference').click();
 assert.equal(nodes.get('planner-reference').value,'1.234567890123');
});
test('Failed live source stays empty until explicit cache restore and paused auto refresh stays paused',async()=>{
 const {nodes,context}=await setup(cacheStatus,{},null,cacheFixture());
 const paths=[];
 context.fetch=async path=>{paths.push(path);return path==='/api/history'?{ok:false,json:async()=>({})}:respond(path);};
 nodes.get('auto-toggle').click();
 await nodes.get('feed-live').events.click();
 assert.equal(paths.length,4);
 assert.equal(nodes.get('price').textContent,'—');
 assert.equal(nodes.get('auto-toggle')['aria-pressed'],'false');
 assert.match(nodes.get('feed-summary').textContent,/3\/4.*Saved data/);
 context.fetch=async path=>{paths.push(path);return cachedReply('xlm-usdc');};
 await nodes.get('feed-saved').events.click();
 assert.equal(paths.at(-1),'/api/pair-cache?pair=xlm-usdc');
 assert.equal(nodes.get('price').textContent,'1.2870000');
 assert.match(nodes.get('stamp').textContent,/Saved/);
 assert.equal(nodes.get('history-error').textContent,'');
});
test('Reserve changes use a prior matching pool and exact asset issuer, never ticker alone',async()=>{
 const data=cacheFixture(),p=structuredClone(data.sources.pools);
 p.observed_ms-=60000;
 p.pools[0].reserves[0].amount='80';
 p.pools[0].reserves[1].asset.issuer='OTHER';
 data.previous={pools:p};
 let app=await setup(cacheStatus,{},null,data);
 assert.doesNotMatch(texts(app.nodes.get('comparison-rows')),/since/);
 p.pools[0].reserves[1].asset.issuer=pub;
 app=await setup(cacheStatus,{},null,data);
 assert.match(texts(app.nodes.get('comparison-rows')),/25.000% since/);
});


test('Saved mode fences all four pending live sources and cancels automatic refresh',async()=>{
 const {nodes,context}=await setup(cacheStatus,{},null,cacheFixture());
 const deferred=[];
 context.fetch=path=>new Promise(done=>deferred.push(()=>done(respond(path))));
 nodes.get('auto-toggle').click();
 const pending=nodes.get('feed-live').events.click();
 assert.equal(deferred.length,4);
 nodes.get('feed-saved').click();
 context.fetch=async()=>cachedReply('xlm-usdc');
 deferred.forEach(f=>f());await pending;await settle();
 assert.match(nodes.get('feed-summary').textContent,/Saved data.*4\/4/);
 assert.equal(nodes.get('auto-toggle')['aria-pressed'],'false');
 assert.equal(nodes.get('planner-reference').value,'1.234567890123');
 assert.equal(nodes.get('planner-run').disabled,false);
 assert.match(nodes.get('soroban-status').textContent,/Saved/);
});
test('Pinned planner demo synchronizes a different cached pair back to all original captures',async()=>{
 const {nodes,context}=await setup({...cacheStatus,planner_v3:true,planner_v4:true,demo_cases_available:true},
   demoFixture.snapshots,v4Fixture.cases,cacheFixture());
 context.fetch=async()=>cachedReply('xlm-aqua');
 nodes.get('pair-select').value='xlm-aqua';await nodes.get('pair-select').events.change();
 context.fetch=async path=>({ok:true,json:async()=>path==='/api/snapshots'?demoFixture.snapshots:structuredClone(v4Fixture.reports.capital)});
 await nodes.get('demo-cases').children[1].events.click();
 assert.equal(nodes.get('pool-pair-select').value,'xlm-usdc');
 assert.match(nodes.get('feed-summary').textContent,/Pinned demo/);
 assert.match(nodes.get('demo-description').textContent,/Reproduced reference/);
 assert.equal(nodes.get('planner-reference').value,'0.1155');
 assert.match(nodes.get('market-title').textContent,/XLM \/ USDC/);
 assert.equal(nodes.get('price').textContent,Number(demoFixture.snapshots.history.series.short.at(-1).price).toFixed(7));
});


const efficiencyFixture=JSON.parse(fs.readFileSync('tests/fixtures/efficiency.json','utf8'));
async function frontierSetup(change=()=>{}){
 const app=await setup({...status,public_reads_available:false,liquidity_planner:true,snapshots_available:true,
  demo_cases_available:true,planner_v3:true,planner_v4:true,capital_efficiency:true},demoFixture.snapshots,v4Fixture.cases);
 const posted=[];
 app.context.fetch=async(path,opts)=>{
  if(path==='/api/snapshots')return {ok:true,json:async()=>demoFixture.snapshots};
  assert.equal(path,'/api/liquidity-plan-v4');
  const p=JSON.parse(opts.body);posted.push(p);
  const r=structuredClone(v4Fixture.reports[p.objective]);r.efficiency=structuredClone(efficiencyFixture);
  change(r,p);
  return {ok:true,json:async()=>r};
 };
 await app.nodes.get('demo-cases').children[1].events.click();
 return {...app,posted};
}
test('Frontier explores both curves without changing the funded plan, JSON or network',async()=>{
 const {nodes,context,posted}=await frontierSetup();
 const get=id=>nodes.get(id);
 assert.equal(get('efficiency').hidden,false,get('planner-error').textContent);
 assert.equal(get('eff-budget').value,'45');
 assert.equal(get('eff-budget').max,'80');
 assert.match(get('eff-turn').textContent,/65,000.*95%/);
 assert.match(get('eff-target').textContent,/45,000/);
 assert.match(get('eff-four').textContent,/64.9924692/);
 assert.match(get('eff-six').textContent,/69.5969432/);
 assert.match(get('eff-mix').textContent,/Aquarius/);
 get('eff-knee').click();
 assert.equal(get('eff-budget').value,'65');
 get('eff-next').click();
 assert.equal(get('eff-budget').value,'66');
 get('eff-first').click();assert.equal(get('eff-budget').value,'45');
 get('eff-budget').value='80';get('eff-budget').events.input();
 assert(get('eff-next').disabled);
 assert.match(get('eff-marginal').textContent,/Highest/);
 assert.match(get('eff-compare').textContent,/35,000.00 USDC more.*0.5936296 bps better/);
 get('eff-pin').click();get('eff-first').click();
 assert.match(get('eff-compare').textContent,/35,000.00 USDC less.*0.5936296 bps worse/);
 get('eff-floor').value='30';get('eff-floor').events.input();
 assert(get('eff-knee').disabled);
 get('eff-risk').value='63';get('eff-risk').events.input();
 assert(get('eff-first').disabled);
 assert.match(get('eff-target').textContent,/No funded ceiling/);
 assert(!get('eff-apply').disabled);
 assert.equal(get('planner-limit').value,'65');
 assert.equal(get('planner-used').textContent,'45,000.00');
 let blob;
 context.URL={createObjectURL(b){blob=b;return 'blob:local';},revokeObjectURL(){}};
 get('planner-download').click();
 const exported=JSON.parse(await blob.text());
 assert.equal(exported.params.max_shortfall_bps,'65');
 assert.deepEqual(exported.efficiency,efficiencyFixture);
 get('eff-reset').click();assert.equal(get('eff-budget').value,'45');
 assert.equal(posted.length,1);
});
test('Chart clicks snap to grid. The robust goal uses six cases and rejects invalid preview limits',async()=>{
 const {nodes,posted}=await frontierSetup();
 const get=id=>nodes.get(id);
 const sel=get('planner-objective');sel.value='robust';await sel.events.change();
 assert.equal(get('eff-budget').value,'80');
 assert.match(get('eff-target').textContent,/No funded/);
 get('eff-chart').getBoundingClientRect=()=>({width:500,left:50});
 get('eff-chart').events.click({clientX:300});
 assert.equal(get('eff-budget').value,'40');
 get('eff-limit').value='70';get('eff-limit').events.input();
 assert(!get('eff-first').disabled);
 get('eff-first').click();assert.equal(get('eff-budget').value,'24');
 for(const x of ['','Infinity','1e2','5001','-1','1.00000001']){
  get('eff-limit').value=x;get('eff-limit').events.input();
  assert(get('eff-apply').disabled);get('eff-apply').click();
 }
 assert.equal(posted.length,2);
 get('planner-budget').events.input();
 assert(get('efficiency').hidden);assert(get('planner-download').disabled);
});
test('Corrupt efficiency scores, weights, missing points or wrong turning markers block display',async()=>{
 for(const mutate of [e=>e.curves.capital.points.pop(),e=>e.curves.robust.points[2].weights[0]=100,
  e=>e.curves.robust.points[1].gain_bps='NaN',e=>e.curves.capital.diminishing_after_percent=1,
  e=>e.curves.capital.points[2].worst_bps='0.0000000',e=>e.pool_ids.reverse()]){
  const {nodes}=await frontierSetup(r=>mutate(r.efficiency));
  assert.match(nodes.get('planner-error').textContent,/did not match/);
  assert(nodes.get('planner-download').disabled);
 }
});


const healthFixture=JSON.parse(fs.readFileSync('tests/fixtures/health.json','utf8'));
async function healthSetup(publicReads=true){
 const app=await setup({...cacheStatus,public_reads_available:publicReads,planner_v4:true,liquidity_health:true},{},null,cacheFixture());
 const run=expr=>vm.runInContext(expr,app.context),get=id=>app.nodes.get(id),paths=[];
 app.context.fullCatalog=healthFixture.scan.rows.map(r=>({id:r.pair_id,base:r.base,quote:r.quote}));
 run('pairCatalog=fullCatalog');
 app.context.window.location.hash='#health';
 app.context.fetch=async(path,opts)=>{
  paths.push(path);
  if(path==='/api/health/review'){
   const body=JSON.parse(opts.body);
   assert.deepEqual(body.current,healthFixture.review.current);
   assert.equal(body.plan_id,healthFixture.review.plan_id);
   return {ok:true,json:async()=>structuredClone(healthFixture.review)};
  }
  assert(['/api/health','/api/health/live'].includes(path));
  const live=path.endsWith('/live');
  return {ok:true,json:async()=>({...structuredClone(healthFixture.scan),mode:live?'LIVE':'SAVED',network_called:live})};
 };
 await run('openHealth()');
 return {...app,run,get,paths};
}
test('Health opens saved, keeps nine issuer-bound pairs, filters and inspects partial coverage offline',async()=>{
 const {get,paths,run}=await healthSetup(false);
 assert.deepEqual(paths,['/api/health']);
 assert.equal(get('health-rows').children.length,9);
 get('health-rows').children[1].children[0].children[0].click();
 assert.match(texts(get('health-reasons')),/soroswap not observed/);
 assert.match(texts(get('health-evidence')),/previous native/);
 get('health-filter').click();
 assert.equal(get('health-rows').children.length,7);
 assert(get('health-live').disabled&&get('health-toggle').disabled);
 await run('scanHealth(true)');
 assert.equal(paths.length,1);
});
test('Health auto mode starts explicitly and pauses while hidden or after read errors',async()=>{
 const {get,paths,run,timers,context,clock}=await healthSetup();
 get('health-interval').value='300';
 await get('health-toggle').events.click();
 assert.deepEqual(paths,['/api/health','/api/health/live']);
 clock.now+=299999;await timers[0]();
 context.document.hidden=true;clock.now++;await timers[0]();
 assert.equal(paths.length,2);
 context.document.hidden=false;await timers[0]();
 assert.equal(paths.length,3);
 context.fetch=async()=>{paths.push('failed');throw Error();};
 clock.now+=300000;await timers[0]();
 assert.equal(run('health.auto'),false);
 assert.equal(get('health-rows').children.length,0);
 assert(get('health-export').disabled);
 clock.now+=300000;await timers[0]();assert.equal(paths.length,4);
});
test('Late results after leaving Health cannot restore a paused scan or overlap another scan',async()=>{
 const {context,get,run}=await healthSetup();
 let release,count=0;
 context.fetch=()=>new Promise(resolve=>{count++;release=resolve;});
 const pending=get('health-toggle').events.click();
 await run('scanHealth(true)');assert.equal(count,1);
 context.window.location.hash='#market';run('route()');
 release({ok:true,json:async()=>({...healthFixture.scan,mode:'LIVE',network_called:true})});
 await pending;
 assert.equal(run('health.auto'),false);
 assert.equal(run('health.scan'),null);
 assert(get('health-export').disabled);
});
test('Health rejects mismatched capture clocks, scope, score, permissions or policy',async()=>{
 const {context,get,run}=await healthSetup();
 for(const change of [s=>s.rows.pop(),s=>s.execution_authorized=true,s=>s.rows[5].quote.issuer='OTHER',
    s=>s.rows[0].score=101,s=>s.rows[0].current.native.freshness.observed_ms++,
    s=>s.rows[1].score=100,s=>s.rows[0].previous.soroban.freshness.policy_id='v1',s=>s.mode='LIVE']){
  const s=structuredClone(healthFixture.scan);change(s);
  context.fetch=async()=>({ok:true,json:async()=>s});
  await run('scanHealth(false)');
  assert.equal(run('health.scan'),null);assert.match(get('health-status').textContent,/invalid/);
 }
});
test('Tracking uses the evaluated plan, reports missed goal, rejects wrong review and forgets on stop',async()=>{
 const {context,get,run,paths}=await healthSetup(false);
 context.plan=structuredClone(v4Fixture.reports.capital);
 run('plannerReport=plan');
 get('track-plan').click();
 await run('openHealth()');
 assert.equal(paths.at(-1),'/api/health/review');
 assert.match(texts(get('health-plans')),/no funded target.*missed/i);
 assert.equal(run('plannerReport.plan_id'),context.plan.plan_id);
 context.fetch=async path=>({ok:true,json:async()=>path==='/api/health'?healthFixture.scan:
    {...healthFixture.review,plan_id:'f'.repeat(64)}});
 await run('scanHealth(false)');
 assert.match(texts(get('health-plans')),/Review unavailable/);
 assert.doesNotMatch(texts(get('health-plans')),/no funded target/i);
 get('health-plans').children[0].children[0].click();
 assert.equal(run('health.plans.size'),0);
});

const labFixture=JSON.parse(fs.readFileSync('tests/fixtures/strategy.json','utf8'));
async function strategySetup(){
 const pairs=labFixture.bt.rows.map(x=>({id:x.pair_id,base:x.base,quote:x.quote}));
 const app=await setup({...cacheStatus,public_reads_available:false,planner_v4:true,liquidity_health:true,strategy_lab:true},{},null,cacheFixture(),pairs);
 const run=x=>vm.runInContext(x,app.context),get=id=>app.nodes.get(id),requests=[];
 app.context.window.location.hash='#strategy';run('route()');
 for(const [k,v] of Object.entries({budget:100000,trade:1000,target:100,native:80,objective:'capital',
     source:'bundle','pair-cap':30,'pool-cap':20,drift:5}))get('lab-'+k).value=String(v);
 get('lab-aqua').checked=true;
 app.context.fetch=async(path,opts)=>{
  requests.push(path);
  const result=structuredClone(path==='/api/backtest'?labFixture.bt:labFixture.pf);
  assert.deepEqual(JSON.parse(opts.body),result.params);
  return {ok:true,json:async()=>result};
 };
 return {...app,run,get,requests};
}
test('Strategy renders held-out rows, real gaps, issuer evidence, and invalidates old assumptions',async()=>{
 const {get,run,requests}=await strategySetup();
 assert.equal(get('strategy-view').hidden,false);
 await get('lab-run').events.click();
 assert.equal(get('lab-result').hidden,false,get('lab-status').textContent);
 assert.equal(run('lab.result.rows.length'),9);
 assert.match(texts(get('lab-summary')),/Manual.*Equal.*DepthAtlas/);
 assert.match(texts(get('lab-detail')),/168 \/ 168/);
 run("lab.focus='usdc-usdc';drawLab()");
 assert.match(texts(get('lab-detail')),/33 \/ 168.*135 gaps/);
 assert.match(texts(get('lab-evidence')),/GCBYVQH/);
 get('lab-budget').events.input();
 assert(get('lab-result').hidden&&get('lab-export').disabled);
 assert.deepEqual(requests,['/api/backtest']);
});
test('Portfolio applies the shared budget, shows token needs and rejects impossible current percentages',async()=>{
 const {get,run,requests}=await strategySetup();
 get('lab-portfolio').click();await get('lab-run').events.click();
 assert.equal(get('lab-result').hidden,false,get('lab-status').textContent);
 assert.match(texts(get('lab-detail')),/Required tokens.*GCBYVQH/);
 assert.match(texts(get('lab-summary')),/unmet/);
 run("lab.weights.get('xlm-usdc').weight.value='101'");
 run("lab.weights.get('xlm-usdc').weight.events.input()");
 assert(get('lab-run').disabled&&get('lab-export').disabled);
 assert.deepEqual(requests,['/api/portfolio']);
});
test('Strategy refuses stale or tampered clocks, identifiers, authorization and weights',async()=>{
 const {get,context}=await strategySetup();
 for(const f of [r=>r.execution_authorized=true,r=>r.frames[2].started_ms=0,r=>r.rows[1].pair_id='fake',
   r=>r.rows[0].price_history.source.freshness.policy_id='old',r=>r.rows[0].strategies[1].points.pop(),r=>r.params.target_bps='99']){
  const response=structuredClone(labFixture.bt);f(response);
  context.fetch=async()=>({ok:true,json:async()=>response});
  await get('lab-run').events.click();assert(get('lab-result').hidden&&get('lab-export').disabled);
 }
 get('lab-portfolio').click();
 const r=structuredClone(labFixture.pf);
 r.rows[0].pools[0].budget_pct=95;
 context.fetch=async()=>({ok:true,json:async()=>r});
 await get('lab-run').events.click();assert(get('lab-result').hidden&&get('lab-export').disabled);
});
test('Changing Strategy mode fences a pending local analysis',async()=>{
 const {get,context,run}=await strategySetup();
 let release;
 context.fetch=()=>new Promise(resolve=>release=resolve);
 const pending=get('lab-run').events.click();
 get('lab-portfolio').click();
 release({ok:true,json:async()=>labFixture.bt});await pending;
 assert.equal(run('lab.result'),null);
 assert(get('lab-result').hidden&&!get('lab-run').disabled);
});

const intelFixture=JSON.parse(fs.readFileSync('tests/fixtures/intelligence.json','utf8'));
async function intelSetup(){
 const app=await strategySetup(),{get,run}=app;
 run('setupIntelligence()');
 for(const [k,v] of Object.entries({source:'bundle',days:'1',fixed:'12',rate:'20',trades:'10',native:'80',address:''}))
  get('intel-'+k).value=v;
 get('lab-intelligence').click();
 run("for(const item of lab.weights.values())item.weight.value='10';invalidateLab()");
 return app;
}
test('Intelligence displays risk, concentration, cost and later observations, then clears stale data',async()=>{
 const {context,get,run}=await intelSetup();
 context.fetch=async(path,opts)=>{
   assert.equal(path,'/api/intelligence');
   assert.deepEqual(JSON.parse(opts.body),intelFixture.params);
   return {ok:true,json:async()=>intelFixture};
 };
 await get('lab-run').events.click();
 assert.equal(get('lab-result').hidden,false,get('lab-status').textContent);
 assert.match(texts(get('lab-chart')),/120.00 USDC.*LP income/);
 assert.match(texts(get('lab-detail')),/Walk-forward/);
 assert.equal(run('lab.result.folds.length'),3);
 assert(get('intel-public').hidden);
 get('intel-fixed').events.input();
 assert(get('lab-export').disabled&&get('lab-result').hidden);
});
test('Intelligence rejects future leakage, wrong issuer and forged source or execution scope',async()=>{
 const {context,get}=await intelSetup();
 for(const mutate of [r=>r.rows[5].quote.issuer='OTHER',r=>r.execution_authorized=true,
    r=>r.source_frame.sources.soroban.freshness.policy_id='old',r=>r.network_called=true,
    r=>r.folds[0].selected_ms=r.folds[0].test_started_ms]){
   const r=structuredClone(intelFixture);mutate(r);
   context.fetch=async()=>({ok:true,json:async()=>r});
   await get('lab-run').events.click();
   assert(get('lab-result').hidden&&get('lab-export').disabled);
 }
});
test('History loads only the selected local pair and rejects the previous selection response',async()=>{
 const {get,context,run}=await intelSetup();
 const q=[];
 get('history-days').value='7';
 context.fetch=path=>new Promise(resolve=>q.push({path,resolve}));
 get('lab-timeline').click();
 assert.equal(q[0].path,'/api/engine?pair=xlm-usdc&days=7');
 get('history-pair').value='xlm-aqua';
 const second=get('history-pair').events.change();
 const result={...catalog[1],pair_id:'xlm-aqua',days:7,kind:'MARKET_HISTORY',network:'MAINNET',policy_id:status.freshness_policy_id,
    draft_authorized:false,execution_authorized:false,network_called:false,expected:2016,step_ms:300000,points:[],latest:null};
 q[1].resolve({ok:true,json:async()=>result});await second;
 q[0].resolve({ok:false,json:async()=>({})});await settle();
 assert.equal(run('analysisUI.history.pair_id'),'xlm-aqua');
 assert.match(get('history-info').textContent,/No valid local samples/);
});
test('No automatic account polling, including on invalid address or background tabs',async()=>{
 const {get,context,run,clock,timers}=await intelSetup();
 get('intel-source').value='history';get('intel-source').events.change();
 let paths=[];
 context.fetch=async path=>{paths.push(path);throw Error();};
 await get('intel-wallet').events.click();
 assert.deepEqual(paths,[]);
 context.document.hidden=true;run('analysisUI.watch=true;analysisUI.next=0');
 clock.now+=300000;await timers[0]();assert.deepEqual(paths,[]);
 context.document.hidden=false;await timers[0]();
 assert.deepEqual(paths,['/api/intelligence']);
 assert(!run('analysisUI.watch'));
});

const decisionFixture=JSON.parse(fs.readFileSync('tests/fixtures/decisions.json','utf8'));
async function decisionSetup(){
 const app=await strategySetup(),{get,run,requests}=app;
 run("setupIntelligence(); setupDecisions({recording_available:false});");
 for(const [key,value] of Object.entries({source:'bundle',budget:'100000',trade:'1000',target:'100',objective:'capital',position:'10000',cost:'12',volume:'',address:''}))get('ds-'+key).value=value;
 app.context.fetch=async(path,opts)=>{
   requests.push(path);
   const r=structuredClone(path==='/api/scanner'?decisionFixture.scan:decisionFixture.lp);
   assert.deepEqual(JSON.parse(opts.body),r.params);
   return {ok:true,json:async()=>r};
 };
 app.context.window.location.hash='#decisions';
 run('route()');
 await new Promise(resolve=>setImmediate(resolve));
 return app;
}
const resilience=JSON.parse(fs.readFileSync('tests/fixtures/resilience.json','utf8'));
async function resilienceView(tab,edit=x=>x){
  const a=await decisionSetup(),{get,context}=a;
  const s=get('rd-focus');
  s.value=resilience.contagion.params.shock.focus;s.events.change();
  get('rd-'+tab).click();
  const root=get('rd-view'),controls=root.children.find(x=>x.className?.includes('da-controls'));
  context.fetch=async(path,opts)=>{
    const reply=structuredClone(resilience[path.split('/').at(-1)]);
    assert.deepEqual(JSON.parse(opts.body),reply.params);
    return {ok:true,json:async()=>edit(reply)};
  };
  const run=()=>controls.children.at(-1).events.click();
  return {...a,root,controls,start:run};
}
test('Contagion map, funding and new scenario invalidate earlier analysis',async()=>{
  const a=await resilienceView('shock');
  await a.start();
  assert.match(texts(a.root),/Recovery order/);
  a.controls.children[0].children[0].events.change();
  assert.doesNotMatch(texts(a.root),/Recovery order/);
  const bad=await resilienceView('shock',x=>{x.rows[1].stressed.options[0].route=['fake'];return x;});
  await bad.start();assert.match(texts(bad.root),/Unable to verify/);
});
test('Benchmark validates matched scores and refuses stale or over-budget data',async()=>{
  const a=await resilienceView('benchmark');await a.start();
  assert.match(texts(a.root),/Window results/);
  for(const edit of [x=>x.summary[0].pass_pct='123',x=>x.windows[0].results.equal.spent_usdc='99999999',
    x=>x.execution_authorized=true,x=>x.frame.sources.soroban.capture_id='0'.repeat(64)]){
    const b=await resilienceView('benchmark',x=>{edit(x);return x;});await b.start();
    assert.match(texts(b.root),/could not be verified/);
  }
});
test('Issuer plan reports scoped history, rejects another asset and ignores late results',async()=>{
  const a=await resilienceView('desk');await a.start();
  assert.match(texts(a.root),/Historical performance/);
  const bad=await resilienceView('desk',x=>{x.desks=[];return x;});await bad.start();
  assert.match(texts(bad.root),/could not be verified/);
  const b=await resilienceView('desk');
  const late=b.start();b.get('rd-map').click();await late;
  assert.doesNotMatch(texts(b.root),/Historical performance/);
});
test('Pyth file is local, bounded to the pool clock and never replaces scanner marks',async()=>{
  const {get,requests,run}=await decisionSetup();
  get('rd-desk').click();
  const panel=get('rd-view').children.at(-1),input=panel.children.at(-2),out=panel.children.at(-1);
  const clock=decisionFixture.scan.frame.sources['xlm-usdc'].observed_ms*1000;
  for(const change of [{},{price_feed_id:7},{feed_update_timestamp:clock-300000001},
       {publish_time:clock+1},{price:0},{exponent:8},{publisher_count:1},{confidence:-1}]){
    const rows=[23,7].map(price_feed_id=>({price_feed_id,channel_name:'real_time',publisher_count:3,
      feed_update_timestamp:clock,publish_time:clock,price:100000000,exponent:-8,confidence:30}));
    Object.assign(rows[0],change);
    input.files=[{size:812,text:async()=>JSON.stringify(rows)}];
    await input.events.change();
    assert.match(out.textContent,Object.keys(change).length?/No comparison/:/Unverified file/);
  }
  assert.deepEqual(requests,['/api/scanner']);
  assert.equal(run('decisions.scan.report_id'),decisionFixture.scan.report_id);
});
test('Decision dashboard ranks nine, reviews LP without wallet and clears changed scenarios',async()=>{
 const {get,requests,run}=await decisionSetup();
 assert.deepEqual(requests,['/api/scanner']);
 assert.equal(get('ds-list').children.length,9);
 assert.equal(run('decisions.key'),'sslx-usdc');
 assert.equal(get('ds-public').hidden,true);
 await get('ds-risk').events.click();
 assert.deepEqual(requests,['/api/scanner','/api/lp-risk']);
 assert.match(texts(get('ds-output')),/Break-even/);
 assert.match(texts(get('ds-output')),/Unknown/);
 get('ds-cost').events.input();
 assert.equal(get('ds-output').hidden,true);
 get('ds-trade').events.input();
 assert.equal(get('ds-body').hidden,true);
});
test('Decision dashboard rejects mismatched assets, policy, network and stale responses',async()=>{
 const {context,get}=await decisionSetup();
 for(const mutation of [r=>r.rows[1].base.issuer='other',r=>r.execution_authorized=true,r=>r.network_called=true,
       r=>r.policy_id='v1',r=>r.rows.pop(),r=>r.rows[1].score=200,r=>r.params.trade_usdc='1']){
  const r=structuredClone(decisionFixture.scan);mutation(r);
  context.fetch=async()=>({ok:true,json:async()=>r});
  await get('ds-run').events.click();assert.equal(get('ds-body').hidden,true);
 }
 let finish;
 context.fetch=()=>new Promise(resolve=>finish=resolve);
 const pending=get('ds-run').events.click();
 get('ds-trade').value='1';get('ds-trade').events.input();
 finish({ok:true,json:async()=>decisionFixture.scan});await pending;
 assert.equal(get('ds-body').hidden,true);
});
test('Decision dashboard carries selected market and assumptions to strategy tools',async()=>{
 const {run,get}=await decisionSetup();
 for(const mode of ['backtest','portfolio']){
  get('ds-'+mode).click();
  assert.equal(run('lab.focus'),'sslx-usdc');
  assert.equal(run('lab.mode'),mode);
  assert.equal(get('lab-aqua').checked,false);
  assert.equal(get('lab-trade').value,'1000');
 }
});
test('Decision dashboard prevents stale or wrong pool analysis and manual request leaks',async()=>{
 const {context,get,requests,run}=await decisionSetup();
 get('ds-address').value='not a public key';
 await get('ds-read').events.click();
 assert.deepEqual(requests,['/api/scanner']);
 for(const change of [r=>r.pool_id='b'.repeat(64),r=>r.stress.pop(),r=>r.earned_fees_usdc='14',r=>r.account={}]){
  const r=structuredClone(decisionFixture.lp);change(r);
  context.fetch=async()=>({ok:true,json:async()=>r});
  await get('ds-risk').events.click();
  assert.equal(get('ds-output').hidden,true);
 }
 run("pickDecision('xlm-yxlm')");
 assert.equal(get('ds-output').hidden,true);
});

test('Decision transfer needs an explicit capped choice above one billion quote units',async()=>{
 const {run,get,context}=await decisionSetup();
 run("pickDecision('aqua-lsp');dsRow().budget_quote='1100000000.0000000';dsRow().trade_quote='11000000.0000000'");
 await get('ds-planner').events.click();
 assert.equal(context.window.location.hash,'#decisions');
 assert.equal(get('ds-cap').hidden,false);
 assert.match(get('ds-transfer').textContent,/1,000,000,000 LSP/);
 context.fetch=async()=>({ok:true,json:async()=>cacheFixture()});
 await get('ds-cap').events.click();
 assert.equal(get('planner-budget').value,'1000000000');
 assert.equal(get('planner-trade').value,'11000000.0000000');
 assert.equal(get('ds-budget').value,'100000');
 assert.equal(run('selectedPair.id'),'aqua-lsp');
});
test('Decision scan refresh avoids hidden tabs, edited inputs and LP work',async()=>{
 const {run,requests,context,get}=await decisionSetup();
 run("decisions.next=1;decisions.scan.params.dataset='history';el('ds-source').value='history'");
 context.document.hidden=true;await run('decisionTick()');
 context.document.hidden=false;
 get('ds-position').events.input();await run('decisionTick()');
 assert.deepEqual(requests,['/api/scanner']);
 run('decisions.hold=false');await run('decisionTick()');
 assert.deepEqual(requests,['/api/scanner','/api/scanner']);
 get('ds-budget').events.input();await run('decisionTick()');
 assert.equal(requests.length,2);
});

test('Mobile decision rows keep labels, secondary measures and selected focus',async()=>{
 const {get}=await decisionSetup();
 const rows=get('ds-list').children;
 assert.equal(rows.length,9);
 assert.equal(rows[0].children[0].children[0]['aria-controls'],'ds-detail');
 assert.deepEqual(Array.from(rows[0].children,c=>c['data-label']),['Market','Priority','Worst · bps','Gain / 1k · bps','Capital · USDC']);
 await get('ds-risk').events.click();
 const table=get('ds-output').children.filter(x=>x.className==='table-wrap').at(-1);
 assert.equal(table.children[0].children[1].children[0].children[5]['data-label'],'Break-even turnover');
});
test('Hosted startup distinguishes scheduled history and blocks all wallet UI',async()=>{
 const pairs=labFixture.bt.rows.map(x=>({id:x.pair_id,base:x.base,quote:x.quote}));
 const app=await setup({...cacheStatus,public_reads_available:false,planner_v4:true,liquidity_health:true,strategy_lab:true,
   intelligence:true,decision_dashboard:true,recording_available:true,hosted_history:true},{},null,cacheFixture(),pairs);
 assert.match(app.nodes.get('app-status').textContent,/RECORDED/);
 assert.equal(app.nodes.get('ds-public').hidden,true);
 assert.equal(app.nodes.get('load-account').disabled,true);
 assert.equal(app.nodes.get('ds-source').value,'history');
});

test('Fire drill changes the shared budget comparison locally and preserves exact token amounts',async()=>{
 const {get,requests}=await decisionSetup();
 assert.equal(get('fd-live').hidden,false);
 assert.equal(get('fd-exits').children.length,6);
 assert.equal(get('fd-exits').children[3]['aria-pressed'],'true');
 assert.match(get('fd-delta').textContent,/\+1 market/);
 assert.match(get('fd-replay').textContent,/no new capital/);
 assert.equal(get('fd-plan').children.length,9);
 assert.match(texts(get('fd-plan')),/yXLM/i);
 get('fd-exits').children[5].click();
 assert.match(get('fd-label').textContent,/90% exit/);
 assert.match(get('fd-delta').textContent,/Same coverage/);
 assert.deepEqual(requests,['/api/scanner']);
 get('ds-trade').events.input();
 assert.equal(get('fd-live').hidden,true);
 assert.equal(get('fd-plan').children.length,0);
});
test('Fire drill rejects stale, corrupted and overcommitted plans',async()=>{
 const {context,get}=await decisionSetup();
 for(const change of [d=>d.cases.pop(),d=>d.cases[0].rows[0].pool_id='x',d=>d.cases[0].covered++,
       d=>d.cases[0].rows[0].units=91,d=>d.cases[0].remaining_usdc='100000.0000001',
       d=>d.replay.entry.observed_ms=decisionFixture.scan.frame.started_ms,
       d=>d.replay.cases[2].covered++,d=>d.price_pct=[20],d=>d.cases[3].rows[0].state='RESTORED']){
   const r=structuredClone(decisionFixture.scan);change(r.fire_drill);
   context.fetch=async()=>({ok:true,json:async()=>r});
   await get('ds-run').events.click();assert.equal(get('ds-body').hidden,true);
 }
});

test('Map keeps both USDC issuers and changes the asset scope locally',async()=>{
 const {get,requests}=await decisionSetup();
 const root=get('rd-view'),s=get('rd-focus'),plot=root.children[0].children[0];
 assert.equal(s.children.length,9);
 assert.equal(plot.children[0].children.length,9);
 assert.equal(plot.children.length,10);
 const sheet=fs.readFileSync('web/mainnet.css','utf8');
 for(const b of plot.children.slice(1)){
   const match=b.className.match(/rd-at-(\d+)-(\d+)/);
   assert.ok(match&&sheet.includes('.'+match[0]+'{left:'+match[1]+'%;top:'+match[2]+'%}'));
   assert.equal(typeof b.style,'object');
 }
 assert.match(texts(plot),/USDC · Circle/);
 assert.match(texts(plot),/USDC · GCBY/);
 plot.children.find(b=>b.textContent==='AQUA').click();
 assert.match(texts(root),/would lose the mapped path/);
 assert.match(texts(root),/BLND/);
 get('rd-alerts').click();
 assert.equal(root.children[2].children.length,9);
 root.children[1].click();
 assert.equal(root.children[2].children.length,4);
 assert.match(texts(root),/Archive/);
 get('rd-report').click();
 assert.match(texts(root),/AQUA · 4 native pools/);
 assert.deepEqual(requests,['/api/scanner']);
 get('ds-target').events.input();
 assert.equal(root.children.length,0);
});
test('Protocol brief and evidence are scoped and no stale export survives edits',async()=>{
 const {get,context}=await decisionSetup();
 const blobs=[];
 context.URL={createObjectURL(blob){blobs.push(blob);return 'blob:local';},revokeObjectURL(){}};
 context.setTimeout=()=>{};
 get('rd-report').click();
 const tools=get('rd-view').children.at(-1);
 tools.children[0].click();tools.children[1].click();
 const md=await blobs[0].text(),report=JSON.parse(await blobs[1].text());
 assert.match(md,/Stellar Mainnet/);assert.match(md,/Modeled withdrawal stress/);
 assert.ok(md.includes(report.report_id)&&md.includes(report.asset.asset.issuer));
 assert.equal(report.asset.id,decisionFixture.scan.liquidity_map.root);
 assert.equal(report.execution_authorized,false);
 assert.ok(report.markets.every(x=>[x.market.a,x.market.b].includes(report.asset.id)));
 get('ds-budget').events.input();tools.children[0].click();assert.equal(blobs.length,2);
});
test('Reject inconsistent map edges, warning references, clock drift and cross-asset reports',async()=>{
 const {get,context}=await decisionSetup();
 for(const corrupt of [
  r=>r.liquidity_map.nodes[1].id='native',r=>r.liquidity_map.edges[0].pool_id='wrong',
  r=>r.early_warning.rows[0].evidence_id='bad',r=>r.early_warning.rows[0].level='PAUSED',
  r=>r.protocol_reports[1].asset.asset.issuer='issuer',r=>r.protocol_reports[0].execution_authorized=true,
  r=>r.protocol_reports[1].stress[1].targeted++,r=>r.protocol_reports[0].frame.observed_ms--
 ]){
  const r=structuredClone(decisionFixture.scan);corrupt(r);
  context.fetch=async()=>({ok:true,json:async()=>r});await get('ds-run').events.click();
  assert.equal(get('ds-body').hidden,true);assert.equal(get('rd-view').children.length,0);
 }
});
