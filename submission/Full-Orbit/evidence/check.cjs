// Node.js 18+. No network, dependencies or writes. Recount exported decisions.
'use strict';
const fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const load=f=>JSON.parse(fs.readFileSync(path.join(__dirname,f+'.json'),'utf8').replace(/^\uFEFF/,''));
const s=load('scanner'),req=load('request'),pool=load('pool'),ledger=load('ledger');
assert.deepEqual(req,{dataset:'history',budget_usdc:'100000',trade_usdc:'100',target_bps:'100',objective:'capital',include_aquarius:false});
const limit=Number(req.target_bps),budget=Number(req.budget_usdc);
const usd=v=>{assert(/^\d+(\.\d{1,7})?$/.test(v));return Math.round(Number(v)*1e7)};
const scope=r=>{assert.equal(r.network,'MAINNET');assert.equal(r.scope,'NATIVE_ONLY');assert.equal(r.execution_authorized,false);assert.equal(r.frame.observed_ms,s.frame.observed_ms)};
scope(s);assert.deepEqual(s.params,req);assert.equal(s.coverage.mode,'RECORDED');
const ids=s.rows.map(x=>x.pair_id).sort();assert.equal(new Set(ids).size,9);
assert.equal(s.rows.length,9);
const sameMarkets=rows=>assert.deepEqual(rows.map(x=>x.pair_id).sort(),ids);
const aqua=s.rows.find(x=>x.pair_id==='aqua-usdc');
assert.equal(pool.id,aqua.pool_id);assert(s.frame.sources['aqua-usdc'].freshness.observed_ledgers.includes(ledger.sequence));
assert.deepEqual(pool.reserves.map(r=>r.asset).sort(),[aqua.base,aqua.quote].map(a=>a.code+':'+a.issuer).sort());
assert.deepEqual(s.fire_drill.cases.map(x=>x.exit_pct),[0,10,25,50,75,90]);
let n=0;
for(const c of s.fire_drill.cases){
 sameMarkets(c.rows);
 for(const [key,field] of [['before','before_bps'],['covered','after_bps'],['equal','equal_bps']]){
  assert.equal(c.rows.filter(x=>Number(x[field])<=limit).length,c[key]);
 }
 // Rust fixed() truncates each nonnegative amount separately at seven decimals.
 // A sum of k truncated outputs loses at most k-1 whole display units.
 const paid=c.rows.filter(x=>x.units>0);
 const diff=usd(c.spent_usdc)-paid.reduce((sum,x)=>sum+usd(x.spent_usdc),0);
 assert(diff>=0&&diff<paid.length);
 assert([0,1].includes(budget*1e7-usd(c.spent_usdc)-usd(c.remaining_usdc)));
 assert.equal(c.rows.reduce((sum,x)=>sum+x.units,0),c.units);
 assert(c.units<=90);
 const r=load(c.exit_pct===50?'depthatlas-performance':'replay-'+c.exit_pct);
 scope(r);assert.deepEqual(r.params,{...req,observed_ms:s.frame.observed_ms,exit_pct:c.exit_pct,hours:24});
 assert.equal(r.budget_slices,90);assert.equal(r.anchors.length,25);
 const ends=r.anchors.map(x=>x?.observed_ms);
 const adj=ends.flatMap((v,i)=>i&&v&&ends[i-1]?[[ends[i-1],v]]:[]);
 assert.deepEqual(r.windows.map(w=>[w.entry,w.exit]),adj);
 assert.equal(r.windows.length,r.eligible_hours);assert.equal(r.missed_hours+r.eligible_hours,24);
 assert.deepEqual(r.summary.map(x=>x.method),['depthatlas','equal','tvl','volume']);
 console.log('\nWithdrawal',c.exit_pct+'% | snapshot, Atlas vs equal',c.covered,c.equal,'| spent',c.spent_usdc);
 for(const b of r.summary){
  const ws=r.windows.filter(w=>w.results[b.method]);assert.equal(ws.length,b.windows);
  if(b.method!=='volume')assert.equal(ws.length,r.eligible_hours);
  let win=0,tie=0,loss=0,passed=0,matched=0;
  for(const w of ws){
   assert(w.entry<=w.decision&&w.decision<w.exit);
   assert.equal(Math.floor(w.exit/300000)-Math.floor(w.entry/300000),12);
   const x=w.results[b.method],y=w.results.depthatlas;
   sameMarkets(x.rows);assert(usd(x.spent_usdc)<=budget*1e7);
   for(const row of x.rows){assert(Number.isFinite(+row.loss_bps));assert.equal(row.met,+row.loss_bps<=limit);n++}
   assert.equal(x.rows.filter(z=>z.met).length,x.covered);
   passed+=x.covered;matched+=y.covered;
   if(y.covered>x.covered)win++;else if(y.covered===x.covered)tie++;else loss++;
  }
  assert.deepEqual([win,tie,loss],[b.wins,b.ties,b.losses]);
  const total=ws.length*9;
  assert(Math.abs(+b.pass_pct-passed*100/total)<1e-6);
  assert(Math.abs(+b.matched_pct-matched*100/total)<1e-6);
  console.log(b.method,passed+'/'+total,'| Atlas',matched+'/'+total,'| W/T/L',win,tie,loss);
  if(c.exit_pct===50&&b.method==='equal')assert.deepEqual([matched,passed,total,win],[131,66,198,22]);
 }
}
console.log('\nPASS',n,'strategy-market observations. This checks exported arithmetic, not independent reserve pricing.');
const refs=load('horizon-pools');
sameMarkets(refs);
for(const x of refs){
 const r=s.rows.find(y=>y.pair_id===x.pair_id);
 assert.equal(x.id,r.pool_id);
 assert.equal(x.url,'https://horizon.stellar.org/liquidity_pools/'+x.id);
 assert.equal(x.fee_bp,30);assert.equal(x.type,'constant_product');
 assert.deepEqual(x.assets,[r.base,r.quote].map(a=>a.issuer?a.code+':'+a.issuer:'native').sort());
 for(const c of s.fire_drill.cases)assert.equal(c.rows.find(y=>y.pair_id===x.pair_id).pool_id,x.id);
}
console.log('PASS',refs.length,'Horizon pool and asset identities.');

// The tour's final chapter uses a separate, real, dated Mainnet export.
const snapshot=load('route-snapshot');
const example=snapshot.venue_review.paths.allocation;
assert.equal(snapshot.execution_authorized,false);
assert.equal(snapshot.network,'MAINNET');
assert.equal(snapshot.frame.observed_ms,1797809116397);
assert.equal(snapshot.venue_review.bell.ledger,66103545);
assert.equal(snapshot.params.exit_pct,50);
assert.equal(snapshot.params.budget_usdc,'100000');
assert.equal(snapshot.params.trade_usdc,'100');
assert.equal(snapshot.params.target_bps,'100');
sameMarkets(example.rows);
const asStroops=v=>{assert.match(v,/^\d+\.\d{7}$/);return BigInt(v.replace('.',''))};
let total=0n;
for(const row of example.rows){
 total+=asStroops(row.allocated_usdc);
 assert.equal(row.passes,row.buy.passes&&row.sell.passes);
 for(const side of [row.buy,row.sell]){
  assert(side.legs.length>=1&&side.legs.length<=3);
  assert.equal(side.passes,Number(side.cost_bps)<=100);
  for(let i=1;i<side.legs.length;i++){
   assert.equal(side.legs[i-1].to,side.legs[i].from);
   assert.equal(side.legs[i-1].out,side.legs[i].in);
  }
  assert.equal(side.legs.at(-1).out,side.output);
 }
}
assert.equal(example.before,example.rows.filter(r=>r.prior).length);
assert.equal(example.after,example.rows.filter(r=>r.passes).length);
assert.equal(example.before,5);assert.equal(example.after,8);
// Native deposits are marked at full precision. fixed() truncates each positive
// mark, their sum, and the reserve separately. Pin this recording's residuals.
assert.equal(example.rows.filter(r=>r.units>0).length,3);
assert.equal(total,855555555548n);
assert.equal(asStroops(example.spent_usdc)-total,2n);
assert.equal(1000000000000n-asStroops(example.spent_usdc)-asStroops(example.unused_usdc),1n);
const covered=example.rows.find(r=>r.pair_id==='aqua-usdc');
assert(covered.prior&&covered.passes&&asStroops(covered.allocated_usdc)===0n);
assert.match(covered.buy.legs[0].venue,/^Aquarius /);
assert.match(covered.sell.legs[0].venue,/70% \+ Native 30%/);
assert.equal(covered.sell.legs[1].venue,'SDEX');
assert.equal(covered.sell.legs[1].from,'native');
console.log('PASS 9 route markets, 18 directional quotes, bridge continuity and 7-place budget reconciliation');

// Same-capture comparison. Recompute demand coverage from the individual rows.
const policies=load('policy-comparison');
const crypto=require('node:crypto');
for(const {report_id,...body} of [snapshot,...policies]){
 assert.equal(crypto.createHash('sha256').update(JSON.stringify(body)).digest('hex'),report_id);
}
assert.deepEqual(policies.map(x=>x.params.objective),['capital','demand','robust']);
for(const [i,report] of policies.entries()){
 const proposal=report.proposal,plan=report.venue_review.paths.allocation;
 assert.equal(report.execution_authorized,false);assert.equal(proposal.execution_authorized,false);
 assert.equal(report.frame.observed_ms,1797810316525);
 assert.equal(report.venue_review.bell.ledger,66103785);
 assert.deepEqual(report.venue_review.rows.map(r=>r.book.sha256),policies[0].venue_review.rows.map(r=>r.book.sha256));
 for(const field of ['activity','registry'])assert.deepEqual(report.venue_review[field],policies[0].venue_review[field]);
 assert.equal(plan.before,5);assert.equal(plan.after,[8,5,6][i]);
 assert.equal(plan.after,plan.rows.filter(r=>r.passes).length);
 assert.equal(proposal.stress_fallback,[3,3,6][i]);
 assert.equal(proposal.stress_fallback,plan.rows.filter(r=>r.stress_fallback).length);
 const amounts=new Map(report.plan.rows.map(r=>[r.pair_id,asStroops(r.volume_usdc)]));
 const volume=state=>plan.rows.filter(r=>state==null||r[state]).reduce((s,r)=>s+amounts.get(r.pair_id),0n);
 const gain=100*Number(volume('passes')-volume('prior'))/Number(volume(null));
 assert(Math.abs(gain-Number(proposal.volume_gain_pp))<1e-7);
 assert.equal(plan.spent_usdc,['85555.5555550','0.0000000','85555.5555554'][i]);
}
console.log('PASS report hashes and three same-frame policies, funding, stress and volume coverage');
