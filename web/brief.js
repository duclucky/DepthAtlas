'use strict';
// A one-page, local PDF with selectable text. Contents use printable ASCII only.
function allocationBrief(s,p){
 const clean=x=>String(x).replace(/[^ -~]/g,' ').replace(/[\\()]/g,'\\$&');
 const blue='0.08 0.28 0.76',ink='0.06 0.14 0.24',muted='0.26 0.33 0.44';
 let body='';
 function rect(x,y,w,h,c){body+=c+' rg '+x+' '+y+' '+w+' '+h+' re f\n';}
 function line(x,y,t,size=10,color=ink,bold=false){
  body+=color+' rg BT /F'+(bold?2:1)+' '+size+' Tf '+x+' '+y+' Td ('+clean(t)+') Tj ET\n';
 }
 rect(0,712,595,130,ink);
 line(36,801,'DepthAtlas    /    STELLAR MAINNET',12,'0.6 0.79 1',true);
 line(36,759,'Liquidity allocation brief',26,'1 1 1',true);
 line(36,733,s.coverage.mode+'    /    '+time(s.frame.observed_ms)+'    /    NATIVE POOLS ONLY',10,'1 1 1');
 const a=s.params;
 line(36,682,'SCENARIO    /    '+a.objective.toUpperCase(),10,blue,true);
 line(36,658,'Budget '+money(a.budget_usdc)+' USDC      Trade '+money(a.trade_usdc)+' USDC      Limit '+percent(a.target_bps)+'      Withdrawal '+p.exit_pct+'%',11);
 line(36,642,'Asset   '+a.asset_id,9,muted);
 rect(34,558,527,78,'0.92 0.95 1');
 [['PASSING',p.covered+' / '+p.rows.length],['EQUAL SPLIT',p.equal+' / '+p.rows.length],['ALLOCATED',money(p.spent_usdc)],['UNUSED',money(p.remaining_usdc)]].forEach(([k,v],i)=>{
  line(46+130*i,608,k,9,muted,true);line(46+130*i,580,v,12,blue,true);
 });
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
 rect(36,101,520,1,blue);line(36,78,'SCAN SHA-256    /    '+s.report_id,9,muted);
 line(36,44,'DepthAtlas     /     Public data, read only',10,ink,true);line(530,44,'1 / 1',10);
 const objs=['<< /Type /Catalog /Pages 2 0 R >>','<< /Type /Pages /Kids [3 0 R] /Count 1 >>',
 '<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents 6 0 R >>',
 '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>','<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>',
 '<< /Length '+body.length+' >>\nstream\n'+body+'endstream'];
 let pdf='%PDF-1.4\n',xref='xref\n0 7\n0000000000 65535 f \n';
 objs.forEach((o,i)=>{xref+=String(pdf.length).padStart(10,'0')+' 00000 n \n';pdf+=(i+1)+' 0 obj\n'+o+'\nendobj\n';});
 return pdf+xref+'trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n'+pdf.length+'\n%%EOF\n';
}
$('pdf').onclick=()=>{if(scan&&plan&&!dirty)download(allocationBrief(scan,plan),'application/pdf','depthatlas-allocation.pdf');};
