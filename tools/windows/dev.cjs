// Only the development entry written by this project's debug executable is eligible.
// The installed application's startup entry has a different name and is never edited.
const {spawn,spawnSync} = require('node:child_process')
const path = require('node:path')
const key = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'
const name = 'ShustropisDev'
const exe = path.join(process.env.CARGO_TARGET_DIR,'debug','smart-typer.exe')
function run(...args) {return spawnSync('reg.exe',args,{encoding:'utf8',windowsHide:true})}
function value() {
  const result=run('query',key,'/v',name)
  return result.stdout?.match(/ShustropisDev\s+REG_SZ\s+([^\r\n]+)/i)?.[1]?.trim()
}
const previous=value()
if(previous && previous.toLowerCase()!==exe.toLowerCase()){
  console.error('Existing ShustropisDev startup entry points elsewhere. Refusing to overwrite it.')
  process.exit(1)
}
function cleanup(){
  if(value()?.toLowerCase()===exe.toLowerCase()){
    const r=run('delete',key,'/v',name,'/f')
    if(r.status!==0) console.warn('Check the ShustropisDev startup entry in Windows.')
  }
}
const cli=path.resolve('node_modules/@tauri-apps/cli/tauri.js')
const child=spawn(process.execPath,[cli,'dev','--config',path.join(__dirname,'local-dev.json')],{stdio:'inherit'})
const timer=setInterval(cleanup,4000)
process.on('SIGINT',()=>{cleanup()})
child.on('close',code=>{clearInterval(timer);cleanup();process.exitCode=code??1})
