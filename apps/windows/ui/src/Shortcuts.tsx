import {useText} from './i18n'
import {useState,type KeyboardEvent} from 'react'
import {invoke} from '@tauri-apps/api/core'

type Chord={mods:number,vk:number}
const labels = {
  device:'切换控制权',back:'返回',home:'主页',recent:'多任务',quick_settings:'展开或收起控制中心',
  volume_down:'降低音量',volume_up:'提高音量',volume_mute:'切换静音',brightness_down:'降低亮度',brightness_up:'提高亮度'
}
type Action=keyof typeof labels
const actions=Object.keys(labels) as Action[]
const groups = [
  {title:'系统导航',icon:'\ue80f',actions:['back','home','recent'],
    hint:'按鼠标中键或 Win + D 返回安卓主页，Alt + Tab 切换安卓应用。'},
  {title:'控制中心',icon:'\ue713',actions:['quick_settings'],
    hint:'按一次展开控制中心，再按一次收起。'},
  {title:'音量',icon:'\ue767',actions:['volume_down','volume_up','volume_mute'],
    hint:'长按音量加减键可连续调节。静音键每按一次切换一次。'},
  {title:'亮度',icon:'\ue706',actions:['brightness_down','brightness_up'],
    hint:'长按可连续调节亮度。部分安卓设备使用亮度键后会关闭自动亮度。'}
] as const
export type Bindings=Record<Action,Chord>&{global_enabled:boolean}
export type KeyState=[Bindings,boolean]
export const disabledHint='从键鼠转发或托盘开始控制，仍可用此组合键返回电脑。'

function same(a:Chord,b:Chord){return a.mods===b.mods&&a.vk===b.vk}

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
  const [tab,setTab]=useState(0)
  const [message,say]=useState('')
  const [saving,setSaving]=useState(false)
  const disabled=busy||saving
  const changed=(id:Action)=>!same(draft[id],state[0][id])
  const duplicate=actions.find(id=>actions.some(other=>other!==id&&same(draft[id],draft[other])))
  const conflicts=duplicate?actions.filter(id=>same(draft[id],draft[duplicate])):[]
  const dirty=actions.some(changed)||draft.global_enabled!==state[0].global_enabled
  const status=duplicate
    ? [t('快捷键不能重复'),display(draft[duplicate]),conflicts.map(id=>t(labels[id])).join(' / ')].join(' · ')
    : t(message||(dirty?'有未保存的修改':''))

  function moveTab(e:KeyboardEvent<HTMLButtonElement>){
    const count=groups.length
    let next:number
    switch(e.key){
      case 'ArrowLeft':next=(tab+count-1)%count;break
      case 'ArrowRight':next=(tab+1)%count;break
      case 'Home':next=0;break
      case 'End':next=count-1;break
      default:return
    }
    e.preventDefault()
    setTab(next)
    document.getElementById('shortcut-tab-'+next)?.focus()
  }
  async function restore(){
    setSaving(true)
    try{
      set(await invoke<Bindings>('default_shortcuts'))
      say('点击保存以应用默认值')
    }catch(e){say(String(e))}
    finally{setSaving(false)}
  }
  async function save(){
    setSaving(true)
    try{
      onSaved(await invoke<KeyState>('shortcuts',{change:draft}))
      say('快捷键已保存并生效')
    }catch(e){say(String(e))}
    finally{setSaving(false)}
  }
  function binding(id:Action){
    const title=t(labels[id])
    const chord=draft[id]
    function edit(next:Chord){say('');set({...draft,[id]:next})}
    return <div className="binding" key={id} role="group" aria-label={title}>
      <div className="split"><b>{title}</b><kbd>{display(chord)}</kbd></div>
      <div className="keyline">
        {modifiers.map(([mask,name])=><button key={mask} aria-pressed={!!(chord.mods&mask)}
          disabled={disabled} onClick={()=>edit({...chord,mods:chord.mods^mask})}>{name}</button>)}
        <span>+</span>
        <select aria-label={title+t('主键')} disabled={disabled} value={chord.vk}
          onChange={e=>edit({...chord,vk:Number(e.target.value)})}>
          {Object.entries(keys).map(([k,v])=><option key={k} value={k}>{v}</option>)}
        </select>
      </div>
    </div>
  }
  return <div className="shortcuts">
    <div className="shortcut-heading">
      <h3>{t('电脑端全局快捷键')}</h3>
      <p id="switch-hint">{t(draft.global_enabled?'按一次控制设备，再按一次返回电脑。':disabledHint)}</p>
      <input type="checkbox" role="switch" aria-label={t('启用电脑端全局快捷键')} aria-describedby="switch-hint"
        checked={draft.global_enabled} disabled={disabled}
        onChange={e=>{say('');set({...draft,global_enabled:e.target.checked})}}/>
    </div>
    {draft.global_enabled&&state[0].global_enabled&&!state[1]&&<p role="alert">{t("当前全局快捷键未注册，请更换组合并保存。")}</p>}
    <section>{binding('device')}</section>
    <div className="shortcut-heading">
      <h3 id="android-shortcuts">{t('安卓快捷键')}</h3><p>{t('仅在控制安卓时生效。')}</p>
    </div>
    <section>
      <div role="tablist" aria-labelledby="android-shortcuts">
        {groups.map((group,i)=><button key={group.title} id={'shortcut-tab-'+i} role="tab"
          aria-selected={tab===i} tabIndex={tab===i?0:-1} aria-controls={'shortcut-panel-'+i}
          aria-description={group.actions.some(changed)?t('有未保存的修改'):undefined}
          onKeyDown={moveTab} onClick={()=>setTab(i)}>
          <i aria-hidden="true">{group.icon}</i>{t(group.title)}
        </button>)}
      </div>
      {groups.map((group,i)=><div key={group.title} role="tabpanel" id={'shortcut-panel-'+i}
        hidden={tab!==i} aria-labelledby={'shortcut-tab-'+i} aria-describedby={'shortcut-hint-'+i}>
        {tab===i&&group.actions.map(binding)}
        <p className="shortcut-hint" id={'shortcut-hint-'+i}><i aria-hidden="true">{'\ue946'}</i>{t(group.hint)}</p>
      </div>)}
    </section>
    <div className="row actions"><div role="status">{status}</div>
      <button disabled={disabled} onClick={()=>void restore()}>{t('恢复全部默认值')}</button>
      <button className="primary" disabled={disabled||!!duplicate} onClick={()=>void save()}>{t("保存快捷键")}</button>
    </div>
  </div>
}
