// Starts AnyOwl and presses Allow whenever somebody asks, as a person would.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { setTimeout as wait } from 'node:timers/promises'
const exe='anyowl', home=process.env.ANYOWL_HOME
execFileSync(exe,['start'],{stdio:'inherit'})
const base='http://127.0.0.1:'+JSON.parse(readFileSync(home+'/daemon.json')).port
const ticket=/ticket=([^&\s]+)/.exec(execFileSync(exe,['page'],{encoding:'utf8'}))[1]
const {key}=await (await fetch(base+'/ui/enter',{method:'POST',body:JSON.stringify({ticket})})).json()
const person=(m,p,b)=>fetch(base+p,{method:m,headers:{'X-Page-Key':key},body:b&&JSON.stringify(b)})
console.log('up')
for(;;await wait(300)){
  const s=await (await person('GET','/ui/state?rev=-1')).json()
  const l=s.links?.[0]
  if(l){ await wait(+process.env.THINK||2500); const r=await person('POST','/ui/links/'+l.id,{yes:true,rights:{most:50}}); console.log('allowed',r.status) }
}
