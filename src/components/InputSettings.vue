<template>
  <dialog ref="panel" class="input-panel" @cancel.prevent="close" @click.self="outside">
    <article>
      <header><h2>{{ t('guard.title') }}</h2><button @click="close" :aria-label="t('common.close')">×</button></header>
      <p>{{ t('guard.protection') }}</p>
      <fieldset :disabled="input.busy || !!input.error || !!input.offline">
        <label class="row"><input type="checkbox" :checked="input.policy.manualOnly" @change="toggle" />{{ t('guard.manual') }}</label>
        <h3>{{ t('guard.excluded') }}</h3>
        <p>{{ t('guard.detail') }}</p>
        <form @submit.prevent="add">
          <input v-model="name" type="text" placeholder="chrome.exe" :aria-label="t('guard.program')" />
          <select v-model="temporary" :aria-label="t('guard.duration')">
            <option :value="false">{{ t('guard.always') }}</option>
            <option :value="true">{{ t('guard.session') }}</option>
          </select>
          <button class="primary" :disabled="!name.trim()">{{ t('guard.add') }}</button>
        </form>
        <button v-if="input.lastApp" class="suggestion" @click="name=input.lastApp">{{ t('guard.last') }} · {{ input.lastApp }}</button>
        <ul v-if="entries.length">
          <li v-for="entry in entries" :key="entry.name">
            <strong>{{ entry.name }}</strong><small>{{ t(entry.temp?'guard.session':'guard.always') }}</small>
            <button @click="remove(entry.name)">{{ t('guard.remove') }}</button>
          </li>
        </ul>
        <p v-else>{{ t('guard.empty') }}</p>
      </fieldset>
      <p v-if="input.saveError" role="alert">{{ input.saveError }}</p>
      <h3>{{ t('guard.diagnostics') }}</h3>
      <dl>
        <dt>{{ t('guard.keyboard') }}</dt><dd>{{ t('guard.'+input.listener) }}</dd>
        <dt>{{ t('guard.picker') }}</dt><dd>{{ pickerHotkey || '—' }}</dd>
        <dt>{{ t('guard.pause') }}</dt><dd>{{ pauseHotkey || '—' }}</dd>
        <template v-if="input.lastApp"><dt>{{ t('guard.lastField') }}</dt><dd>{{ input.lastApp }} · {{ t('guard.'+input.field) }}</dd></template>
      </dl>
      <p v-if="input.listener==='waiting'">{{ t('guard.press') }}</p>
      <p v-if="input.listener==='failed' || input.error">{{ t('guard.restart') }}</p>
      <p v-for="(issue,i) in issues" :key="i" role="alert">{{ issue }}</p>
      <button v-if="pickerError || pauseError" @click="applyStoredHotkey">{{ t('guard.retry') }}</button>
      <footer><button @click="close">{{ t('common.close') }}</button></footer>
    </article>
  </dialog>
</template>
<script setup lang="ts">
import {computed,ref,watch} from 'vue'
import {useI18n} from 'vue-i18n'
import {input,issues,settingsOpen,saveInput,refreshInput} from '../guard'
import {pickerHotkey,pauseHotkey,pickerError,pauseError,applyStoredHotkey} from '../hotkey'
const {t}=useI18n()
const panel=ref<HTMLDialogElement>()
const name=ref('')
const temporary=ref(false)
const entries=computed(()=>[...input.policy.excluded.map(name=>({name,temp:false})),...input.temporary.map(name=>({name,temp:true}))])
watch(()=>settingsOpen.value,open=>{
  if(open){void refreshInput();panel.value?.showModal()}else panel.value?.close()
},{flush:'post'})
function close(){settingsOpen.value=false}
function outside(e:MouseEvent){
  const r=panel.value!.getBoundingClientRect()
  if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)close()
}
async function toggle(e:Event){
  const box=e.target as HTMLInputElement
  const manualOnly=box.checked
  box.checked=input.policy.manualOnly
  await saveInput({...input.policy,manualOnly},input.temporary)
}
async function add(){
  let app=name.value.trim().toLowerCase()
  if(!app)return
  if(!app.endsWith('.exe'))app+='.exe'
  const excluded=input.policy.excluded.filter(x=>x!==app)
  const session=input.temporary.filter(x=>x!==app)
  if(temporary.value)session.push(app)
  else excluded.push(app)
  if(await saveInput({...input.policy,excluded},session))name.value=''
}
function remove(app:string){
  void saveInput({...input.policy,excluded:input.policy.excluded.filter(x=>x!==app)},input.temporary.filter(x=>x!==app))
}
</script>
<style scoped>
.input-panel{margin:auto;max-width:96vw;overflow:auto;width:min(530px,94vw);max-height:90vh;padding:0;border:1px solid var(--border);border-radius:14px;background:var(--bg-panel);color:var(--text-main);box-shadow:0 12px 50px #0003;text-align:left;white-space:normal}
.input-panel::backdrop{background:#0005}
article{padding:20px;line-height:1.45;font-size:14px}
header,footer,form,li,.row{display:flex;align-items:center;gap:8px}
header,li{justify-content:space-between}
footer{justify-content:flex-end;margin-top:16px}
h2{font-size:19px;margin:0}h3{font-size:15px;margin:18px 0 6px}
p,small,dt{color:var(--text-muted)}p{margin:8px 0 12px;overflow-wrap:anywhere}
fieldset{padding:0;border:0;margin:0;min-width:0}
button,select,input[type=text]{font:inherit;padding:6px 10px;border:1px solid var(--border);border-radius:6px;color:inherit;background:var(--bg-base)}
button{cursor:pointer}button:disabled{opacity:.55;cursor:default}
.primary{color:var(--accent-contrast);background:var(--accent)}
.suggestion{border:0;background:transparent;color:var(--accent);padding-left:0;overflow-wrap:anywhere}
input[type=text]{flex:1;min-width:110px}form{flex-wrap:wrap}
ul{list-style:none;padding:0;margin:8px 0}li{padding:7px 0;border-bottom:1px solid var(--border)}strong{overflow-wrap:anywhere;flex:1}
dl{display:grid;grid-template-columns:auto 1fr;gap:6px;margin:10px 0}dd{text-align:right;margin:0;overflow-wrap:anywhere}
[role=alert]{color:var(--danger,#d45446)}
</style>
