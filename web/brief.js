'use strict';
// A one-page, local PDF with selectable text. Contents use printable ASCII only.
function launchBrief(x){
 const p=x.params,usd=n=>n==null?'out of range':money(n);
 const name=s=>s.replaceAll('→','via').replaceAll('·','/');
 let body='';
 function line(y,text,size=11,bold=false){
  const t=String(text).replace(/[^ -~]/g,' ').replace(/[\\()]/g,'\\$&');
  body+='0.06 0.14 0.24 rg BT /F'+(bold?2:1)+' '+size+' Tf 36 '+y+' Td ('+t+') Tj ET\n';
 }
 line(792,'DepthAtlas    /    STELLAR ISSUER LAB',12,true);
 line(749,p.code+'    /    Launch simulation',23,true);
 line(724,x.mode+'    /    '+time(x.source_ms)+'    /    No issuance or execution');
 line(690,'Supply '+usd(p.supply)+'    /    Price '+p.price_usdc+' USDC    /    Budget '+usd(p.budget_usdc)+' USDC');
 line(670,'Trade '+usd(p.trade_usdc)+' USDC    /    '+p.target_bps+' bps    /    '+p.withdrawal_pct+'% removed    /    '+p.depeg_pct+'% price loss');
 line(632,x.recommended?'Lowest capital passing design    /    '+name(x.recommended):'No design passes within budget',14,true);
 x.rows.forEach((r,i)=>{
  const y=586-i*142;
  line(y,name(r.design)+'    /    '+(r.ready?'PASS':'FAIL'),13,true);
  line(y-20,'Minimum USDC after withdrawal    '+usd(r.needed_usdc)+'    /    With price loss    '+usd(r.stress_needed_usdc));
  line(y-39,'Buy / sell    '+r.buy_bps+' / '+r.sell_bps+' bps    /    Max trade    '+usd(r.max_trade_usdc)+' USDC');
  line(y-58,r.issue_tokens+' '+p.code+'    +    '+r.counter_units+' '+r.counter+'    /    Idle '+usd(r.idle_usdc)+' USDC',10);
  line(y-77,'Price loss tests    '+r.stress.map(s=>s.depeg_pct+'% '+(s.pass?'pass':'fail')).join('   '),10);
  if(r.passed_samples!=null)line(y-96,'Bridge passed '+r.passed_samples+' of '+x.samples+' hourly points ('+x.reconstructed_samples+' reconstructed, '+x.requested_samples+' requested).',10);
 });
 line(146,'Each design uses the budget independently. Both sides count toward capital.',10);
 line(129,'Balanced hypothetical pools. Only the XLM bridge uses market history. No live Curve quote.',10);
 line(112,'Whole-USDC limits    /    Capital 1B    /    Trade 10M    /    Available supply also constrains capital.',10);
 line(64,'REPORT    /    '+x.report_id,9);
 return makePDF(body);
}
function allocationBrief(s,p,proposal=false,dated=false){
 const clean=x=>String(x).replace(/[^ -~]/g,' ').replace(/[\\()]/g,'\\$&');
 const blue='0.08 0.28 0.76',ink='0.06 0.14 0.24',muted='0.26 0.33 0.44';
 let body='';
 function rect(x,y,w,h,c){body+=c+' rg '+x+' '+y+' '+w+' '+h+' re f\n';}
 function line(x,y,t,size=10,color=ink,bold=false){
  body+=color+' rg BT /F'+(bold?2:1)+' '+size+' Tf '+x+' '+y+' Td ('+clean(t)+') Tj ET\n';
 }
 rect(0,712,595,130,ink);
 line(36,801,'DepthAtlas    /    STELLAR MAINNET',12,'0.6 0.79 1',true);
 line(36,759,proposal?'Treasury funding review':'Liquidity allocation brief',26,'1 1 1',true);
 line(36,733,(dated||!current(s)?'HISTORICAL':s.coverage.mode)+'    /    '+time(s.frame.observed_ms)+'    /    NATIVE ONLY / Review '+time(s.proposal.recheck_at_ms),9,'1 1 1');
 const a=s.params;
 line(36,682,'SCENARIO    /    '+a.objective.toUpperCase(),10,blue,true);
 line(36,658,'Budget '+money(a.budget_usdc)+' USDC      Trade '+money(a.trade_usdc)+' USDC      Limit '+percent(a.target_bps)+'      Withdrawal '+p.exit_pct+'%',11);
 line(36,642,'Asset   '+a.asset_id,9,muted);
 rect(34,558,527,78,'0.92 0.95 1');
 [['PASSING',p.covered+' / '+p.rows.length],['EQUAL SPLIT',p.equal+' / '+p.rows.length],['ALLOCATED',money(p.spent_usdc)],['UNUSED',money(p.remaining_usdc)]].forEach(([k,v],i)=>{
  line(46+130*i,608,k,9,muted,true);line(46+130*i,580,v,12,blue,true);
 });
 if(proposal){
  const d=s.treasury,eff=p.impact;
  const row=(y,values,head=false)=>values.forEach((v,i)=>line([36,155,257,349,454][i],y,v,head?8:9,head?blue:ink,head||i===0));
  row(532,['POLICY','USDC','NOMINAL PASS','STRESS PASS','VOLUME'],true);
  d.strategies.forEach((x,i)=>row(514-i*16,[titles[x.objective],money(x.spent_usdc),x.nominal+' / '+p.rows.length,x.stressed+' / '+p.rows.length,pct(x.volume_coverage_pct)]));
  line(36,443,'Demand floor '+pct(d.demand_floor_pct)+'    /    Priority '+(d.priority||'none')+'    /    Stress uses the recent depth drop and +/-20% prices.',9,muted);
  line(36,421,'REVIEW QUEUE    /    '+(d.prior_ms?'Compared with '+time(d.prior_ms):'Prior hour unavailable'),10,blue,true);
  row(401,['MARKET','USDC','DEPTH CHANGE','ALERT','REVIEW'],true);
  d.rows.forEach((x,i)=>{
   const y=383-19*i;rect(36,y+13,521,.5,'0.83 0.87 0.93');
   row(y,[label(market(x.pair_id)),money(x.spent_usdc),pct(x.depth_change_pct),x.warning.replaceAll('_',' '),x.action.replaceAll('_',' ')]);
  });
  line(36,208,'COUNTERFACTUAL    /    NATIVE POOLS',10,blue,true);
  ['Against no funding: '+eff.extra_passes+' extra passes. Volume gain '+(eff.incremental_coverage_pp==null?'unavailable':Number(eff.incremental_coverage_pp).toFixed(5)+' percentage points')+'.',
   'Deposit difference vs equal split: '+money(eff.mean_capital_saved_vs_equal_usdc)+' USDC saved. Modeled cost reduction: '+money(eff.mean_probe_savings_usdc)+' USDC.',
   'One independent quote per direction per market at nominal prices. No financial returns assumed.',
   s.coverage.mode==='ARCHIVED'?'No matched venue snapshot in this archive.':money(s.venue_review.review_capital_usdc)+' USDC of deposits overlap with passing routes using SDEX or eligible Soroswap pools.',
   'Native withdrawal only. Orders can change. Unverified Soroban pricing excluded. No execution.'].forEach((v,i)=>line(36,186-i*16,v,9,muted));
 }else{
 const cols=[36,146,224,297,400,487];
 const row=(y,x,header)=>x.forEach((v,i)=>line(cols[i],y,v,header?9:10,header?muted:ink,header||!i));
 row(527,['MARKET','BEFORE','AFTER','USDC','OUTCOME','LEDGER'],true);
 p.rows.forEach((r,i)=>{
  const y=497-30*i;rect(36,y+18,521,.6,'0.83 0.87 0.93');
  row(y,[label(market(r.pair_id)),percent(r.before_bps),percent(r.after_bps),money(r.spent_usdc),outcome[r.state],s.frame.sources[r.pair_id].freshness.observed_ledgers[0]]);
 });
 line(36,208,'METHOD AND LIMITS',10,blue,true);
 const rules={capital:'Fewest slices for maximum passing markets.',coverage:'Use extra slices to strengthen tight funded margins.',
 robust:'Worst recent depth drop, +/-20% price tests and a spare slice where feasible.',
 demand:'Minimum turnover '+a.min_turnover_pct+'%. Priority '+(a.priority_pair||'none')+'. Discount sparse volume and activity.'};
 [rules[a.objective],
 'Used '+pct(p.utilization_pct)+'    /    Volume covered '+pct(p.volume_coverage_pct)+'    /    Exposed '+(p.shock_exposed_usdc==null?'N/A':money(p.shock_exposed_usdc))+' USDC',
 'Exposure counts deposits missing at least one recent depth shock. Historical samples only.',
 '90 slices across selected markets. Both directions must pass. USDC* has a separate issuer.',
 'Native pools only. No order books, Soroban swaps, fees earned or execution. No funds move.'].forEach((v,i)=>line(36,186-i*16,v,10,muted));
 }
 rect(36,101,520,1,blue);line(36,78,'SCAN SHA-256    /    '+s.report_id,9,muted);
 line(36,44,'DepthAtlas     /     Public data, read only',10,ink,true);line(530,44,'1 / 1',10);
 return makePDF(body);
}
function makePDF(body){
 const objs=['<< /Type /Catalog /Pages 2 0 R >>','<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
 '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>',
 '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>','<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>',
 '<< /Length '+body.length+' >>\nstream\n'+body+'endstream'];
 let pdf='%PDF-1.4\n',xref='xref\n0 7\n0000000000 65535 f \n';
 objs.forEach((o,i)=>{xref+=String(pdf.length).padStart(10,'0')+' 00000 n \n';pdf+=(i+1)+' 0 obj\n'+o+'\nendobj\n';});
 return pdf+xref+'trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n'+pdf.length+'\n%%EOF\n';
}
$('proposal').onclick=()=>exportScan('treasury');
$('pdf').onclick=()=>exportScan('allocation');

function routeBrief(s,dated=false){
 const d=s.proposal,a=s.params,p=s.venue_review.paths.allocation;
 const ink='0.06 0.14 0.24',blue='0.08 0.28 0.76',gray='0.28 0.34 0.42';
 let body='';
 function line(x,y,t,n=10,c=ink,b=false){
  const text=String(t).replace(/[^ -~]/g,' ').replace(/[\\()]/g,'\\$&');
  body+=c+' rg BT /F'+(b?2:1)+' '+n+' Tf '+x+' '+y+' Td ('+text+') Tj ET\n';
 }
 function bar(x,y,w,h,c){body+=c+' rg '+x+' '+y+' '+w+' '+h+' re f\n'}
 bar(0,722,595,120,ink);
 line(34,806,'DepthAtlas    /    STELLAR MAINNET    /    '+s.coverage.mode+'    /    '+time(s.frame.observed_ms),10,'0.72 0.85 1',true);
 line(34,766,'Treasury route proposal  /  '+(dated||!current(s)?'HISTORICAL  /  ':'')+d.decision,16,'1 1 1',true);
 line(34,740,d.status+'     /     '+titles[p.objective]+'     /     Recheck by '+time(d.recheck_at_ms),11,'1 1 1');
 line(34,695,'Budget '+money(a.budget_usdc)+' USDC    /    Trade '+money(a.trade_usdc)+'    /    Limit '+a.target_bps+' bps    /    Native exit '+a.exit_pct+'%',10);
 line(34,677,'Evidence '+d.input_id.slice(0,16)+'    /    '+d.reason.replaceAll('_',' ')+'    /    '+(d.mandate||'No launch override'),9,gray);
 bar(34,599,527,61,'0.92 0.95 1');
 [['BEFORE',p.before+' / '+d.pairs.length],['AFTER',p.after+' / '+d.pairs.length],['PLANNED USDC',money(p.spent_usdc)],['RESERVE USDC',money(p.unused_usdc)]].forEach(([k,v],i)=>{
  line(44+i*130,639,k,9,gray,true);line(44+i*130,614,v,14,blue,true);
 });
 const row=(y,l,h=false)=>l.forEach((v,i)=>line([34,139,245,382,483][i],y,v,h?8:9,h?blue:ink,h||!i));
 row(570,['MARKET','USDC','DECISION','EXTERNAL NEED','STRESS'],true);
 d.pairs.forEach((r,i)=>{
  const y=547-i*22;bar(34,y+15,525,.5,'0.82 0.86 0.91');
  row(y,[label(s.rows.find(x=>x.pair_id===r.pair_id)),money(r.amount_usdc),actionsByMarket[r.action],!r.passes?'Unresolved':r.external_dependency?'Yes':'No',r.stressed?'Pass':'Miss']);
 });
 line(34,337,'IMPACT AND DEPENDENCIES',11,blue,true);
 const pp=d.volume_gain_pp==null?'Unavailable':Number(d.volume_gain_pp).toFixed(4)+' percentage points';
 const lines=[
  'Increase in observed volume coverage vs no funding    '+pp,
  d.incremental_activity_usdc==null?'Activity is incomplete.':d.incremental_activity_usdc+' of '+money(d.observed_activity_usdc)+' USDC in reported six-hour activity added.',
  'Network gain (pp) '+(d.network_gain_pp??'unknown')+' / Activity per 100 USDC '+(d.increment_per_100_usdc??'unknown'),
  'Review '+(d.evidence_flags.join(', ')||'no extra flags')+' / Priority basis '+(d.mandate_reason||'none'),
  d.external_dependencies.length+' passing pairs need other sources or paths. '+d.stress_fallback+' pass direct native stress.',
  'Stress removes external depth and applies recent depth loss and +/-20% price movement.',
  'Recheck on quote loss, issuer changes, a peg alert or an unavailable venue.',
  'Each direction uses an independent quote. USDC* denotes the second issuer.',
  'Both assets must be available. This simulation cannot sign or submit transactions.'
 ];
 lines.forEach((v,i)=>line(34,313-16*i,v,9,gray));
 line(34,165,'EVIDENCE CHECKS',10,blue,true);
 const issues=p.screening.reasons.map(k=>guardText[k]);
 if(!issues.length)issues.push('No blocking discrepancy in the sampled checks. Coverage can change.');
 for(let i=0;i<issues.length;i++)line(34+Math.floor(i/4)*264,147-(i%4)*12,issues[i],8,gray);
 bar(34,98,526,1,blue);line(34,78,'SCAN SHA-256   /   '+s.report_id,9,gray);
 line(34,45,'DepthAtlas    /    Public data, read only',10,ink,true);line(525,45,'1 / 1');
 return makePDF(body);
}
