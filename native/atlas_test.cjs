// Standalone site tests with a new headless browser profile and no external navigation.
const assert=require('node:assert/strict'),fs=require('node:fs'),puppeteer=require('puppeteer');
const origin=process.argv.includes('--public')?'https://depthatlas.xyz':'http://127.0.0.1:'+Number(process.argv[2]||18986);
const dest='native/target';
(async()=>{
 const browser=await puppeteer.launch({executablePath:process.env.EDGE_EXE||'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:'new',args:[...(process.env.ATLAS_TEST_EDGE_IP?['--host-resolver-rules=MAP depthatlas.xyz '+process.env.ATLAS_TEST_EDGE_IP]:[]),'--disable-background-networking','--no-first-run','--disable-sync']});
 try {
 const page=await browser.newPage(),errors=[];
 page.on('pageerror',e=>errors.push(String(e)));
 page.on('console',m=>{if(m.type()==='error')console.warn(m.text())});
 await page.setRequestInterception(true);
 let failRecorded=false;
 page.on('request',r=>failRecorded && r.url()===origin+'/api/scanner' && JSON.parse(r.postData()).dataset==='history'?
   r.respond({status:503,contentType:'application/json',body:'{}'}):r.url().startsWith(origin+'/')||r.url().startsWith('blob:')?r.continue():r.abort());
 const client=await page.target().createCDPSession();
 await client.send('Page.setDownloadBehavior',{behavior:'allow',downloadPath:require('node:path').resolve(dest)});
 // Current exports are asynchronous. Verify the refreshed report or an explicit block.
 async function checkExport(id){
  const r=await page.evaluate(async id=>{
   const downloadOriginal=download;
   let file;
   download=(body,type,name)=>{file={name,type,hash:body.includes(scan.report_id),dated:body.includes('HISTORICAL')}};
   const source=scan;
   try{await document.getElementById(id).onclick()}finally{download=downloadOriginal}
   return {file,archive:archived,ready:!!scan&&!busy,checked:scan&&current(scan)&&sameReview(source,scan),message:document.querySelector('#message').textContent};
  },id);
  assert(r.ready,JSON.stringify(r));
  if(r.archive||r.checked){
   assert(r.file?.hash&&r.file.type==='application/pdf',JSON.stringify(r));
   assert.equal(r.file.dated,r.archive);
  }else{
   assert(!r.file);assert.match(r.message,/Export paused/);
  }
 }
 for(const width of [1440,390,320]){
   await page.setViewport({width,height:width>1000?960:844});
   await page.goto(origin+(origin.startsWith('https')?'/':'/atlas'),{waitUntil:'domcontentloaded'});
   await page.waitForFunction(()=>document.querySelectorAll('#rows button').length===9||document.querySelector('#state').textContent.includes('paused'));
   const value=await page.$eval('#state',el=>el.textContent);console.log(width,value);
   assert.equal(await page.$$eval('#map g[role]',a=>a.length),9);
   assert.equal(await page.$$eval('#paths > button',a=>a.length),9);
   const archive=await page.evaluate(()=>scan.coverage.mode==='ARCHIVED');
   assert.equal(await page.$$eval('#capital-network .periods button',a=>a.length),archive?0:3);
   assert.equal(await page.$eval('#route-summary',e=>e.hidden),archive);
   if(!archive)assert(await page.evaluate(()=>routeBrief(scan).includes(scan.report_id)));
   if(!archive && width===1440){
    await page.$eval('#weekly',e=>{e.click();lastAttempt=0;checkClock()});
    await page.waitForFunction(()=>document.querySelector('#capital-network').textContent.includes('/ 7 matched windows'),{timeout:50000});
    assert(await page.$eval('#capital-network',e=>e.textContent.includes('03:00 UTC')&&e.textContent.includes('new days recorded')));
   }
   await page.$eval('#l-run',e=>e.click());
   await page.waitForSelector('#l-output details');
   assert.equal(await page.$$eval('#l-output details',a=>a.length),3);
   assert(await page.evaluate(()=>pct(99.9983856)==='99.9984%'&&pct(0.00001)==='<0.0001%'&&percent('100.49')==='1.0049%'));
   await page.screenshot({path:dest+'/atlas-'+width+'.png'});
   assert(await page.evaluate(()=>scan.venue_review.rows.length===9&&scan.treasury.strategies.length===4&&document.querySelectorAll('#queue .decision').length===9));
   assert(await page.evaluate(()=>document.querySelector('#insight .impact').textContent.includes('Volume gain')));
   if(width===1440){
    const memo=await page.evaluate(()=>allocationBrief(scan,plan,true));
    assert(memo.includes('Treasury funding review')&&memo.includes('REVIEW QUEUE')&&memo.includes('COUNTERFACTUAL'));
    fs.writeFileSync(dest+'/atlas-treasury.pdf',memo,'ascii');
    await checkExport('proposal');
    console.log('Order books with two-sided depth',await page.evaluate(()=>scan.venue_review.book_complete));
   }
   assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
   await page.$eval('[aria-label="Inspect AQUA"]',e=>e.dispatchEvent(new MouseEvent('click')));
   await page.waitForFunction(()=>document.querySelectorAll('#rows button').length===4);
   assert(await page.evaluate(()=>focus.id.startsWith('AQUA:')&&plan.rows.length===4&&scan.pairs.every(k=>focus.pairs.includes(k))));
   if(width===1440){
    const pdf=await page.evaluate(()=>allocationBrief(scan,plan));
    assert(pdf.includes('AQUA:')&&!pdf.includes('SSLX / USDC')&&pdf.includes(' / 4'));
    fs.writeFileSync(dest+'/atlas-aqua.pdf',pdf,'ascii');
    await page.$eval('a[href="#treasury"]',e=>e.click());
    await page.$eval('#scenario-name',e=>{e.value='Issuer review'});
    await page.$eval('#save-plan',e=>e.click());
    await page.waitForSelector('#saved-list article details');
    await page.$eval('#strategies button:nth-of-type(3)',e=>e.click());
    await page.waitForFunction(()=>scan?.params.objective==='robust'&&scan.pairs.length===4);
    assert(await page.$eval('#saved-list',e=>e.textContent.includes('Different settings')));
    await page.$eval('#saved-list button',e=>e.click());
    await page.waitForFunction(()=>scan?.params.objective==='capital'&&scan.pairs.length===4);
    await page.waitForSelector('#saved-list article details');
    await page.$eval('#saved-list button:last-child',e=>e.click());
    assert.equal((await page.$$('#saved-list article')).length,0);
    await page.$eval('#venue-review button',e=>e.click());
    assert(await page.$eval('#venue-detail',e=>e.textContent.includes('SDEX')));
    await page.$eval('#test',e=>e.click());
    await page.waitForSelector('#export:not([hidden])');
    assert(await page.evaluate(()=>report.params.asset_id===focus.id&&report.pairs.length===4&&report.windows.every(w=>w.results.equal.rows.length===4)));
   }
   await page.$eval('#all',e=>e.click());
   await page.waitForFunction(()=>document.querySelectorAll('#rows button').length===9);
   await page.select('#objective','demand');
   await page.select('#priority','usdc-usdx');
   await page.select('#mandate','issuer_launch');
   await page.$eval('#run',e=>e.click());
   await page.waitForSelector('#result:not([hidden])');
   assert(await page.evaluate(()=>scan.params.priority_pair==='usdc-usdx'&&scan.proposal.mandate_reason==='issuer_launch'&&plan.rows.length===9&&document.documentElement.scrollWidth<=innerWidth+1));
   await page.select('#objective',width===1440?'robust':'coverage');
   await page.select('#exit','75');
   assert(await page.$eval('#result',r=>r.hidden));
   await page.$eval('#run',e=>e.click());
   await page.waitForSelector('#result:not([hidden])');
   assert.match(await page.$eval('#reason',e=>e.textContent),/75%/);
   if(width===1440){
    const pdf=await page.evaluate(()=>allocationBrief(scan,plan));
    assert(pdf.startsWith('%PDF-1.4')&&pdf.includes('75%'));
    fs.writeFileSync(dest+'/atlas-brief.pdf',pdf,'ascii');
    await checkExport('pdf');
   }
 }
 await page.goto(origin+'/performance',{waitUntil:'domcontentloaded'});
 await page.waitForSelector('#export:not([hidden])',{timeout:45000});
 console.log(await page.$eval('#metrics h3',e=>e.innerText));
 assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1));
 if(await page.evaluate(()=>!report.windows.length&&report.requested_hours===24)){
   await page.$eval('#metrics button',e=>e.click());
   await page.waitForFunction(()=>report?.requested_hours===72,{timeout:45000});
 }
 assert.equal(await page.$$eval('#metrics .table',a=>a.length),8);
 assert(await page.evaluate(()=>report.summary.at(-1).method==='unfunded'&&report.summary[0].impact.extra_passes===report.summary[0].passed-report.summary.at(-1).passed));
 assert(await page.evaluate(()=>report.execution_authorized===false && report.summary.every(x=>!x.windows||x.windows===x.losses+x.ties+x.wins)));
 if(await page.$eval('#period',e=>!e.hidden)){
  for(const hours of [72,168]){
   await page.select('#period',String(hours));
   await page.waitForFunction(h=>report?.requested_hours===h,{timeout:45000},hours);
   console.log(await page.$eval('#metrics h3',e=>e.innerText));
  }
 }
 await page.screenshot({path:dest+'/atlas-performance.png',fullPage:true});
 const id=await page.evaluate(()=>graph.nodes.find(n=>asset(n.asset)==='USDC*').id);
 await page.goto(origin+'/performance#issuer='+encodeURIComponent(id),{waitUntil:'domcontentloaded'});
 await page.waitForFunction(key=>typeof report!=='undefined'&&report?.params.asset_id===key,{},id);
 assert(await page.evaluate(()=>report.pairs.join()==='usdc-usdc'&&report.params.asset_id===focus.id));
 if(!await page.$eval('#period',e=>e.hidden)){
   failRecorded=true;
   await page.goto(origin+'/atlas',{waitUntil:'domcontentloaded'});
   await page.waitForFunction(()=>document.querySelector('#state').textContent.includes('Archived example'));
   assert.match(await page.$eval('#message',e=>e.textContent),/unavailable/);
   await page.waitForSelector('#result:not([hidden])');
   assert.match(await page.$eval('#state',e=>e.innerText),/Archived example/);
   failRecorded=false;
   await page.$eval('#refresh',e=>e.click());
   await page.waitForFunction(()=>document.querySelector('#state').textContent.includes('Mainnet'));
   assert.equal(await page.$$eval('#rows button',a=>a.length),9);
   console.log('PASS - simulated 503, marked archive and recorded recovery');
 }
 assert.deepEqual(errors,[]);
 console.log('PASS · map, issuer filters, plan, PDF, matched benchmarks, desktop and mobile widths');
 }finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1});