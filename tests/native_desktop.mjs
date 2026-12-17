// End-to-end tests use a loopback HTTP fixture, isolated profile and a real desktop process.
import {spawn, spawnSync} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve, dirname} from 'node:path';
import {createServer} from 'node:http';
import {once} from 'node:events';
import {createHash} from 'node:crypto';
import {setTimeout as delay} from 'node:timers/promises';
import assert from 'node:assert/strict';
import { torrentPeers } from './torrent_peers.mjs';

const binary=resolve(process.argv[2]||'target/release/burst-desktop'+(process.platform==='win32'?'.exe':''));
const root=await mkdtemp(join(tmpdir(),'burst-test-'));
const bytes=Buffer.alloc(5*1024*1024+375);
for(let i=0;i<bytes.length;i++)bytes[i]=i%251;
const sha=(data)=>createHash('sha256').update(data).digest('hex');
let torrentAnnounce;
const fixture=createServer((req,res)=>{
 if(req.url.startsWith("/tracker?") && torrentAnnounce) return res.end(torrentAnnounce);
 if(req.url==='/index'){
  res.writeHead(200,{'Content-Type':'text/html'});
  return res.end('<title>Local</title><a href="/file.zip">test</a>');
 }
 if(req.url==='/plain'){res.writeHead(200,{'Content-Length':4});return res.end('text')}
 const range=req.headers.range?.match(/^bytes=(\d+)-(\d+)$/);
 if(!range){res.writeHead(200,{'Content-Length':bytes.length});return res.end(bytes)}
 const a=Number(range[1]),b=Number(range[2]);
 res.writeHead(206,{'Content-Length':b-a+1,'Content-Range':'bytes '+a+'-'+b+'/'+bytes.length,'ETag':'"abc"'});
 setTimeout(()=>res.end(bytes.subarray(a,b+1)),40);
});
fixture.listen(0,'127.0.0.1');
await once(fixture,'listening');
const origin='http://127.0.0.1:'+fixture.address().port;
const reserve=createServer();reserve.listen(0,'127.0.0.1');await once(reserve,'listening');
const port=reserve.address().port;reserve.close();await once(reserve,'close');
const base='http://127.0.0.1:'+port;
const desktopEnv={...process.env,BURST_PROFILE:root,BURST_PORT:String(port),BURST_DISABLE_DHT:'1',BURST_NO_CLIPBOARD:'1'};
let proc;
async function launch(){
 proc=spawn(binary,['--headless'],{windowsHide:true,stdio:['ignore','inherit','inherit'],env:desktopEnv});
 await until(async()=>{if(proc.exitCode!==null)throw Error('Desktop exited '+proc.exitCode);return fetch(base+'/settings').then(r=>r.ok).catch(()=>false)});
}
async function until(fn){
 for(let i=0;i<200;i++){const result=await fn();if(result)return result;await delay(100)}
 throw Error('Timeout: '+fn);
}
async function api(path,data,method=data?'POST':'GET'){
 const r=await fetch(base+path,{method,headers:{'Content-Type':'application/json'},body:JSON.stringify(data),signal:AbortSignal.timeout(10000)});
 const text=await r.text();assert.ok(r.ok,path+' '+r.status+' '+text.slice(0,300));return JSON.parse(text)
}
async function host(url){
 const child=spawn(join(dirname(binary),'native_host'+(process.platform==='win32'?'.exe':'')),[],{windowsHide:true,env:{...process.env,BURST_PORT:String(port)}});
 const input=Buffer.from(JSON.stringify({url}));
 const header=Buffer.alloc(4);header.writeUInt32LE(input.length);
 child.stdin.end(Buffer.concat([header,input]));
 const frames=[];for await(const chunk of child.stdout)frames.push(chunk);
 const result=Buffer.concat(frames);
 assert.equal(result.readUInt32LE(),result.length-4);
 const message=JSON.parse(result.subarray(4));assert.ok(message.success,message.error);
 return message;
}
async function stop(){
 const exit=once(proc,'exit',{signal:AbortSignal.timeout(7000)});await fetch(base+'/shutdown',{method:'POST'}).catch(()=>{});assert.equal((await exit)[0],0)
}
function ws(path){
 const socket=new WebSocket(base.replace('http','ws')+path);
 const messages=[];socket.onmessage=e=>messages.push(JSON.parse(e.data));return {socket,messages}
}
const payload=(name)=>({url:origin+'/file.zip',output_path:join(root,name),interface_ips:['127.0.0.1']});
try{
 const legacy=createServer((req,res)=>{
  if(req.url==='/settings') return res.end(JSON.stringify({settings:{DOWNLOAD_PATH:root}}));
  res.writeHead(404).end();
 });
 legacy.listen(port,'127.0.0.1');
 await once(legacy,'listening');
 try{
  const blocked=spawn(binary,['--headless'],{windowsHide:true,env:desktopEnv});
  assert.equal((await once(blocked,'exit',{signal:AbortSignal.timeout(7000)}))[0],1);
 }finally{
  legacy.close();
  await once(legacy,'close');
 }
 await launch();
 const desktop=await api('/desktop-instance');
 assert.equal(desktop.protocol,'burst-desktop-v1');
 assert.match(desktop.version,/^\d+\.\d+\.\d+$/);
 const duplicate=spawn(binary,['--headless'],{windowsHide:true,env:desktopEnv});
 assert.equal((await once(duplicate,'exit',{signal:AbortSignal.timeout(7000)}))[0],0);
 assert.equal((await fetch(base+'/desktop-instance',{headers:{Origin:'https://unrelated.example'}})).status,403);
 assert.equal((await fetch(base+'/settings',{headers:{Origin:'https://unrelated.example'}})).status,403);
 await api('/settings',{settings:{THEME_MODE:'dark',DOWNLOAD_PATH:root,BASE_CHUNK_SIZE:524288}});
 assert.equal((await api('/settings')).settings.THEME_MODE,'dark');
 assert.ok((await api('/disk-space')).free_bytes>0);
 assert.equal((await api('/analyze',payload('a'))).content_length,bytes.length);
 assert.equal((await api('/batch-scan',{url:origin+'/index'})).total,1);
 assert.equal((await api('/url-type?url='+encodeURIComponent(origin+'/index'))).type,'html_page');
 const event=ws('/ws/events');
 await once(event.socket,'open');
 const {job_id:id}=await api('/download',{...payload('a'),paused:true});
 await until(()=>event.messages.find(e=>e.data.job_id===id));
 event.socket.close();
 const path='/download/'+id;
 assert.equal((await api(path)).status,'paused');
 await api(path+'/resume',{});
 await until(async()=> (await api(path)).total_downloaded>0);
 await api(path+'/pause',{});
 const {job_id:second}=await api('/download',{...payload('second'),paused:true});
 await stop();await launch();
 assert.equal((await api('/download/'+second)).status,'paused');
 await api('/download/'+second+'/cancel',{});
 assert.equal((await api(path)).status,'paused');
 const progress=ws('/ws/'+id);await once(progress.socket,'open');
 await api(path+'/resume',{});
 await until(()=>progress.messages.find(v=>v.status==='completed'||v.status==='failed'));
 const last=progress.messages.at(-1);assert.equal(last.status,'completed',last.error);
 assert.equal(last.chunk_map.committed_count,11);
 assert.equal(sha(await readFile(join(root,'a'))),sha(bytes));
 assert.ok((await api('/verify-checksum',{file_path:join(root,'a'),expected:sha(bytes)})).match);
 console.log('Verified range transfer, restart, WebSockets, history and checksums');
 assert.equal((await host('__ping__')).ping,'pong');
 const routed=await host(origin+'/plain');
 await until(async()=> (await api('/download/'+routed.data.job_id)).status==='completed');
 assert.equal(await readFile(join(root,'plain'),'utf8'),'text');
 console.log('Verified native messaging framing and browser-to-desktop transfer');
 const schedule=await api('/schedule',{...payload('b'),url:origin+'/plain',repeat:'once',scheduled_time:new Date(Date.now()+1500).toISOString()});
 assert.ok(schedule.schedule_id);
 await until(async()=> (await api('/history')).history.find(j=>j.output_path===join(root,'b')));
 assert.equal(await readFile(join(root,'b'),'utf8'),'text');
 await writeFile(join(root,'report.txt'),'previous run');
 await writeFile(join(root,'report (1).txt'),'another run');
 const daily=await api('/schedule',{...payload('report.txt'),url:origin+'/plain',repeat:'daily',scheduled_time:new Date(Date.now()+1200).toISOString()});
 const copy=join(root,'report (2).txt');
 await until(async()=> (await api('/history')).history.some(j=>j.output_path===copy));
 assert.equal(await readFile(copy,'utf8'),'text');
 assert.equal(await readFile(join(root,'report.txt'),'utf8'),'previous run');
 assert.equal(await readFile(join(root,'report (1).txt'),'utf8'),'another run');
 const next=(await api('/schedules')).schedules.find(entry=>entry.schedule_id===daily.schedule_id);
 assert.ok(new Date(next.scheduled_time)>new Date(daily.scheduled_time));
 await api('/schedules/'+daily.schedule_id,undefined,'DELETE');
 console.log('Verified recurring downloads preserve existing files and advance to the next run');
 await api('/file',{file_path:join(root,'a')},'DELETE');
 await api('/history/clear',{});
 assert.equal((await api('/history')).history.length,0);
 const {job_id:cid}=await api('/download',{...payload('cancel'),paused:true});
 await api('/download/'+cid+'/cancel',{});
 assert.equal((await api('/download/'+cid)).status,'cancelled');
 const torrent=Buffer.concat([Buffer.from('d4:infod6:lengthi4e4:name8:test.bin12:piece lengthi16384e6:pieces20:'),createHash('sha1').update('test').digest(),Buffer.from('ee')]);
 const torrent_path=join(root,'sample.torrent');await writeFile(torrent_path,torrent);
 const meta=await api('/torrent/inspect',{torrent_path});
 assert.equal(meta.files[0].size,4);
 const {job_id:tid}=await api('/torrent/start',{magnet_uri:torrent_path,output_path:join(root,'seed'),wait_for_selection:true});
 const tp='/torrent/'+tid;
 await until(async()=> (await api(tp)).files?.length);
 assert.equal((await api(tp+'/files/deselect-all',{})).selected_size,0);
 assert.equal((await api(tp+'/files/priorities',{priorities:{0:4}})).selected_size,4);
 await api('/download/'+tid+'/cancel',{});
 console.log('Verified scheduled single-stream transfer, file deletion, cancellation and torrent selection');
 const peers=await torrentPeers(origin+'/tracker', data=>{torrentAnnounce=data});
 try {
  const peerFile=join(root,'priority.torrent');
  const target=join(root,'priority-download');
  await writeFile(peerFile,peers.torrent);
  const {job_id}=await api('/torrent/start',{
   magnet_uri:peerFile,output_path:target,interface_ips:peers.clients,
   file_priorities:{0:1,1:7,2:0},
  });
  await until(async()=>{
   const state=await api('/download/'+job_id);
   assert.notEqual(state.status,'failed',state.error);
   return state.status==='completed';
  });
  assert.equal(sha(await readFile(join(target,'z.bin'))),sha(peers.expected));
  assert.ok(peers.requests[0].piece>=1 && peers.requests[0].piece<=16);
  assert.ok(peers.requests.some(request=>request.piece===0));
  assert.ok(peers.requests.every(request=>request.piece!==17));
  assert.deepEqual(new Set(peers.requests.map(request=>request.source)),new Set(peers.clients));
  console.log('Verified torrent priority, skipped files, peer source sockets and file integrity');
 } finally {
  peers.close();
 }
 if (process.env.BURST_LEGACY_PYTHON) {
  const legacy = await torrentPeers(origin+'/tracker', data=>{torrentAnnounce=data});
  try {
   const torrentPath=join(root,'python-partial.torrent');
   const output=join(root,'python-downloads');
   await writeFile(torrentPath,legacy.torrent);
   await stop();
   const generated=spawnSync(process.env.BURST_LEGACY_PYTHON,[
    'tests/make_python_partial_torrent.py',torrentPath,output,root,
   ],{encoding:'utf8'});
   assert.equal(generated.status,0,generated.stderr);
   const id=generated.stdout.trim().split(/\r?\n/).at(-1);
   await launch();
   const route='/download/'+id;
   assert.equal((await api(route)).status,'paused');
   await api(route+'/resume',{});
   await until(async()=>{
    const state=await api(route);
    assert.notEqual(state.status,'failed',state.error);
    return state.status==='completed';
   });
   assert.equal(sha(await readFile(join(output,'priority','z.bin'))),sha(legacy.expected));
   assert.ok(legacy.requests.length>0);
   assert.ok(legacy.requests.every(request=>request.piece!==1),'Python-verified piece was downloaded again');
   await stop();
   await launch();
   assert.ok(!(await api('/active-jobs')).job_ids.includes(id),'completed import must not reappear');
   console.log('Verified Python libtorrent partial-file import and resume without fetching its existing piece');
  } finally {
   legacy.close();
  }
 }
 await stop();
}finally{
 if(proc?.exitCode===null){proc.kill();await once(proc,'exit').catch(()=>{})}
 fixture.closeAllConnections();fixture.close();
 await rm(root,{recursive:true,force:true,maxRetries:3});
}
