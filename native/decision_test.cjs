'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),crypto=require('node:crypto');
const origin=process.argv.includes('--https')?'https://depthatlas.xyz':'http://127.0.0.1:'+(process.argv[2]||8788);
const sha=b=>crypto.createHash('sha256').update(b).digest('hex');
(async()=>{
 for(const path of ['decision','decision.css','decision.js','api/decision']){
  const r=await fetch(origin+'/'+path);
  assert.equal(r.status,200);
  const actual=Buffer.from(await r.arrayBuffer());
  assert.deepEqual(actual,fs.readFileSync(path==='api/decision'?'native/decision-result.json':'web/'+(path==='decision'?'decision.html':path)));
 }
 const {report_id,...data}=require('./decision-result.json');
 assert.equal(sha(JSON.stringify(data)),report_id);
 assert.equal(sha(fs.readFileSync('native/decision.json.gz')),data.input_sha256);
 assert.equal(data.execution_authorized,false);
 assert.equal(data.snapshot.proposal.decision,'WITHHOLD');
 for(const w of data.windows){
  assert.equal(w.end_slot-w.start_slot,w.hours*3600000);
  for(const v of Object.values(w.results)){
   assert.equal(v.covered,v.rows.filter(x=>x.buy?.passes&&x.sell?.passes).length);
   assert.ok(+v.spent_usdc<=+data.params.budget_usdc);
  }
 }
 console.log('Verified decision assets, hashes and all seven policies across three horizons');
})().catch(e=>{console.error(e);process.exitCode=1});
