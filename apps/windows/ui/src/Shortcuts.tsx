import {useText} from './i18n'
import {useState} from 'react'
import {invoke} from '@tauri-apps/api/core'

type Chord={mods:number,vk:number}
export type Bindings=Record<'device'|'back'|'home'|'recent',Chord>
const actions = [['device','切换控制权'],['back','返回'],['home','主页'],['recent','多任务']] as const
export type KeyState=[Bindings,boolean]

const keys:Record<number,string>={8:'Backspace',9:'Tab',13:'Enter',27:'Esc',32:'Space',33:'PageUp',34:'PageDown',35:'End',36:'Home',37:'←',38:'↑',39:'→',40:'↓',45:'Insert',46:'Delete'}
for(let i=0;i<26;i++)keys[65+i]=String.fromCharCode(65+i)
for(let i=0;i<10;i++){keys[48+i]=String(i);keys[96+i]='Num '+i}
for(let i=0;i<24;i++)keys[112+i]='F'+(i+1)
const modifiers:[number,string][]=[[2,'Ctrl'],[1,'Alt'],[4,'Shift'],[8,'Win']]
export function display(c:Chord){
  return [...modifiers.filter(([mask])=>mask&c.mods).map(([,name])=>name),keys[c.vk]].join(' + ')
}

export function Shortcuts({state,onSaved,busy}:{state:KeyState,onSaved:(state:KeyState)=>void,busy:boolean}){
  const t=useText()
  const [draft,set]=useState(state[0])
  const [message,say]=useState('')
  const [saving,setSaving]=useState(false)
  async function save(){
    setSaving(true)
    try{
      onSaved(await invoke<KeyState>('shortcuts',{change:draft}))
      say('快捷键已保存并生效')
    }catch(e){say(String(e))}
    finally{setSaving(false)}
  }
  return <>
    <h3>{t("键盘快捷键")}</h3>
    <p>{t("控制时，Win + D 返回安卓主页，Alt + Tab 切换安卓应用。")}</p>
    {!state[1]&&<p role="alert">{t("当前全局快捷键未注册，请更换组合并保存。")}</p>}
    <section>
      {actions.map(([id,title])=>{
        const chord=draft[id]
        function edit(next:Chord){say('');set({...draft,[id]:next})}
        return <div className="binding" key={id}>
          <div className="split"><b>{t(title)}</b><kbd>{display(chord)}</kbd></div>
          {id==='device'&&<small>{t("再次按下返回电脑。以下导航键仅在控制时生效。")}</small>}
          <div className="keyline">
            {modifiers.map(([mask,name])=><button key={mask} aria-pressed={!!(chord.mods&mask)}
              disabled={busy||saving} onClick={()=>edit({...chord,mods:chord.mods^mask})}>{name}</button>)}
            <span>+</span>
            <select aria-label={t(title)+t('主键')} disabled={busy||saving} value={chord.vk}
              onChange={e=>edit({...chord,vk:Number(e.target.value)})}>
              {Object.entries(keys).map(([k,v])=><option key={k} value={k}>{v}</option>)}
            </select>
          </div>
        </div>
      })}
      <div className="row actions"><div aria-live="polite">{t(message)}</div>
        <button disabled={busy||saving} onClick={()=>void invoke<Bindings>('default_shortcuts').then(v=>{set(v);say('点击保存以应用默认值')}).catch(e=>say(String(e)))}>{t("恢复默认")}</button>
        <button className="primary" disabled={busy||saving} onClick={()=>void save()}>{t("保存快捷键")}</button>
      </div>
    </section>
  </>
}
