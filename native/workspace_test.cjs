const fs=require('node:fs'),vm=require('node:vm'),check=require('node:assert/strict');
const root=process.argv.includes('--https')?'https://depthatlas.xyz':'http://127.0.0.1:'+(process.argv[2]||8788);
const read=async path=>(await fetch(root+path)).json();
(async()=>{
 const hostedRoot=process.argv.includes('--public');
 for(const path of ['/',...(hostedRoot?['/workspace','/atlas.js','/brief.js','/atlas.css']:[]),'/mainnet.css','/radar.js','/mainnet.js','/decisions.js']){
   const res=await fetch(root+path);
   check.equal(res.status,200);
   check.deepEqual(Buffer.from(await res.arrayBuffer()),fs.readFileSync('web'+(path==='/'?(hostedRoot?'/atlas.html':'/index.html'):path==='/workspace'?'/index.html':path)));
 }
 const init=eval(fs.readFileSync('tests/mainnet_web.cjs','utf8').split("test('Mainnet startup")[0]+'\nsetup');
 const status=await read('/api/status');
 check.equal(status.public_reads_available,false);check.equal(status.execution_authorized,false);
 const a=await init(status,await read('/api/snapshots'),await read('/api/demo-scenarios-v4'),await read('/api/pair-cache?pair=xlm-usdc'),await read('/api/pairs'));
 const el=id=>a.nodes.get(id),ctx=a.context,inside=x=>vm.runInContext(x,ctx);
 const paths=[],blobs=[];
 ctx.URL={createObjectURL(blob){blobs.push(blob);return 'blob:local';},revokeObjectURL(){}};
 ctx.setTimeout=()=>{};
 ctx.fetch=(path,opts)=>{paths.push(path);return fetch(root+path,opts)};
 ctx.window.location.hash='#decisions';
 inside('decisions.active=true');
 if(status.hosted_history){
   check.equal(el('ds-source').value,'history');
   check.equal(el('ds-source').disabled,false);
   check.equal(el('intel-source').value,'history');
   const markup=fs.readFileSync('web/index.html','utf8');
   for(const id of ['ds-budget','ds-target','ds-objective']){
     const value=markup.split('id="'+id+'"')[1].match(/value="([^"]+)"/)[1];
     el(id).value=value;
   }
   console.log(inside("dsParams()"));
   await inside('runDecisions()');
 }else await el('fd-demo').events.click();
 console.log(el('ds-status').textContent);
 check.equal(el('ds-body').hidden,false);
 const data=inside('decisions.scan');
 if(status.hosted_history){
  const ready=await read('/readyz');
  check.equal(ready.ready,true);check.equal(ready.pairs,9);
  check.equal(data.coverage.last_slot,ready.slot);
  check.equal(data.coverage.mode,'RECORDED');
  console.log('CURRENT',ready.slot,data.coverage.samples);
 }
 const assets=data.liquidity_map.nodes;
 const textOf=o=>o.textContent+' '+o.children.map(textOf).join(' ');
 const focus=assets.find(n=>n.asset.code==='AQUA');
 el('rd-focus').value=focus.id; el('rd-focus').events.change();
 for(const k of ['shock','benchmark','desk']){
   el('rd-'+k).click();
   const view=el('rd-view'),controls=view.children.find(x=>x.className?.includes('da-controls'));
   await controls.children.at(-1).events.click();
   console.log(k,textOf(view).slice(-140));
   const out=view.children[view.children.indexOf(controls)+2];
   check.equal(out.children.at(-1).textContent,'Export analysis · JSON');
   out.children.at(-1).click();
   const raw=await blobs.at(-1).text();
   const exported=JSON.parse(raw);
   check.equal(exported.execution_authorized,false);
   if(k==='benchmark'&&exported.windows.length===0){
    check.match(textOf(out),/No comparison is available/);
    check.ok(exported.coverage.missing_anchors>0);
    check.ok(exported.summary.every(row=>row.windows===0));
   }
 }

 check.equal(status.product,'DepthAtlas');
 check.equal(el('guide-banner').hidden,false);
 const fixture=n=>JSON.parse(fs.readFileSync('tests/fixtures/'+n+'.json','utf8'));
 const post=async(name,p,code=200)=>{
   const r=await fetch(root+'/api/'+name,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(p)});
   check.equal(r.status,code,name);
   const x=await r.json();check.equal(x.execution_authorized,false);return x;
 };
 const demo=await read('/api/demo-scenarios-v4');
 for(const c of demo.cases){
   ctx.testCase=c;
   await inside("applyDemoCase(testCase)");
   check.match(el('demo-description').textContent,/Reproduced reference plan/);
 }
 for(const c of demo.cases)for(const objective of ['capital','robust']){
   const p={...c.params,objective};
   ctx.testPlan=await post('liquidity-plan-v4',p);
   ctx.params=p;inside('plannerScope(testPlan,params);showPlanner(testPlan)');
   const {pool_capture_id,soroban_capture_id}=p;
   const rp={plan_id:ctx.testPlan.plan_id,current:{pool_capture_id,soroban_capture_id},params:p};
   check.equal((await post('health/review',rp)).state,'AWAITING_NEW_SOURCES');
   await post('health/review',{...rp,plan_id:'0'.repeat(64)},400);
 }
 console.log('Planner and review OK');
 ctx.scanData=await read('/api/health');check.ok(inside('validHealth(scanData,false)'));
 for(const [mode,p] of [['backtest',fixture('strategy').bt.params],['portfolio',fixture('strategy').pf.params],['intelligence',fixture('intelligence').params]]){
   if(mode==='intelligence'&&status.hosted_history)p.dataset='history';
   ctx.params=p;ctx.result=await post(mode,p);inside("lab.mode='"+mode+"'");
   check.ok(inside(mode==='intelligence'?'validReview(result,params,false)':'validLab(result,params)'),mode);
   console.log(mode,'OK');
 }
 await post('lp-risk',{...fixture('decisions').lp.params,dataset:status.hosted_history?'history':'bundle'});
 inside("lab.mode='timeline'");
 el('history-days').value='1';
 for(const p of await read('/api/pairs')){
   el('history-pair').value=p.id;
   await inside("refreshTimeline()");
   if(status.hosted_history){
      check.ok(inside('analysisUI.history?.points.length')>0,p.id+': '+el('history-info').textContent);
      check.equal(inside('analysisUI.history?.archived'),undefined);
      check.ok(inside('analysisUI.history.latest.slot')>=data.coverage.last_slot);
   }else check.equal(inside('analysisUI.history?.points.length'),168,p.id+': '+el('history-info').textContent);
 }
 for(const path of ['submit','sign','account','orders','health/live']){
    check.equal((await fetch(root+'/api/'+path,{method:'POST',headers:{'content-type':'application/json'},body:'{}'})).status,403);
 }
 check.equal((await fetch(root+'/api/status',{headers:{origin:'https://example.org'}})).status,403);
 check.equal((await fetch(root+'/api/scanner',{method:'POST',headers:{'content-type':'application/json'},body:'{"nested":{"x":1,"x":2}}'})).status,400);
 console.log('PASS · dashboard, 9 timelines and read-only guards');
})().catch(e=>{console.error(e);process.exitCode=1});
