<template>
  <section class="shots" tabindex="0" @paste="paste" :aria-label="t('shots.title')">
    <header>
      <strong>{{ t('shots.title') }} · {{ items.length }}/4</strong>
      <button type="button" :disabled="busy || items.length >= 4" @click="input?.click()">{{ t('shots.add') }}</button>
      <input ref="input" type="file" accept="image/png,image/jpeg" multiple hidden @change="pick" />
    </header>
    <p>{{ t('shots.hint') }}</p>
    <p v-if="items.length">{{ t('shots.manual') }}</p>
    <div v-for="(item,i) in items" :key="i" class="shot">
      <button class="thumb" :title="t('shots.open')" @click="show(item)"><img :src="url(item)" :alt="t('shots.title')+' '+(i+1)" /></button>
      <button :disabled="busy" @click="copy(item)">{{ t('shots.copy') }}</button>
      <button :disabled="busy" @click="remove(i)">{{ t('shots.remove') }}</button>
    </div>
    <span role="status">{{ message }}</span>
    <dialog ref="dialog" @close="large=''">
      <img v-if="large" :src="url(large)" :alt="t('shots.title')" />
      <button autofocus @click="dialog?.close()">{{ t('shots.close') }}</button>
    </dialog>
  </section>
</template>
<script setup lang="ts">
import {computed,ref,onBeforeUnmount} from 'vue'
import {useI18n} from 'vue-i18n'
import {store,fitsImages,type ShortcutRule} from '../store'
const props=defineProps<{rule:ShortcutRule}>()
const {t}=useI18n()
const items=computed(()=>props.rule.screenshots || [])
const input=ref<HTMLInputElement>(),dialog=ref<HTMLDialogElement>()
const busy=ref(false),message=ref(''),large=ref('')
let mounted=true
onBeforeUnmount(()=>{mounted=false})
const url=(s:string)=>'data:image/png;base64,'+s
function show(s:string){large.value=s;dialog.value?.showModal()}
function remove(i:number){
  props.rule.screenshots=items.value.filter((_,index)=>index!==i)
  message.value=''
}
async function encode(file:File){
  if(!['image/png','image/jpeg'].includes(file.type)||file.size>12*1024*1024)throw Error()
  const image=await createImageBitmap(file)
  try {
    const {width,height}=image
    if(width>4096||height>4096||width*height>12000000)throw Error()
    // Re-encode pixels only. Never persist the original path, EXIF or clipboard HTML.
    const canvas=document.createElement('canvas')
    canvas.width=width;canvas.height=height
    const ctx=canvas.getContext('2d')
    if(!ctx)throw Error()
    ctx.drawImage(image,0,0)
    const data=canvas.toDataURL('image/png').split(',')[1]
    if(!data||data.length>4*1024*1024)throw Error()
    return data
  }finally{image.close()}
}
async function add(files:File[]){
  if(busy.value||!files.length)return
  const rule=props.rule
  busy.value=true;message.value=t('shots.busy')
  try{
    if(items.value.length+files.length>4)throw Error()
    const result:string[]=[]
    for(const file of files)result.push(await encode(file))
    if(!mounted||store.activeShortcut!==rule||rule.isDeleted)return
    if(!fitsImages(store.shortcuts,result)){message.value=t('shots.total');return}
    rule.screenshots=[...items.value,...result]
    message.value=''
  }catch{message.value=t('shots.error')}
  finally{busy.value=false}
}
function pick(){
  if(!input.value)return
  const files=Array.from(input.value.files||[])
  input.value.value=''
  void add(files)
}
function paste(e:ClipboardEvent){
  const files=Array.from(e.clipboardData?.files||[])
  if(files.length){e.preventDefault();void add(files)}
}
async function copy(s:string){
  busy.value=true
  try{
    const bytes=Uint8Array.from(atob(s),c=>c.charCodeAt(0))
    const blob=new Blob([bytes],{type:'image/png'})
    await navigator.clipboard.write([new ClipboardItem({'image/png':blob})])
    message.value=t('shots.copied')
  }catch{message.value=t('shots.failed')}
  finally{busy.value=false}
}
</script>
<style scoped>
.shots{border:1px solid var(--border,#8886);border-radius:8px;padding:12px;margin:12px 0}
.shots:focus-within{outline:2px solid var(--accent,#287acb);outline-offset:1px}
header,.shot{display:flex;align-items:center;gap:10px;flex-wrap:wrap}
header{justify-content:space-between}
p{font-size:13px;line-height:1.45;margin:7px 0;opacity:.85}
button{padding:5px 10px;cursor:pointer}
button:disabled{opacity:.55;cursor:default}
.shot{padding:6px 0}
.thumb{padding:0;cursor:zoom-in}
.thumb img{width:118px;height:70px;object-fit:contain;display:block}
dialog{background:var(--bg-panel,white);color:inherit;border:1px solid #8886;border-radius:10px}
dialog::backdrop{background:#0008}
dialog img{display:block;max-width:85vw;max-height:75vh;margin-bottom:10px}
[role=status]{font-size:13px}
input[hidden]{display:none}
</style>
