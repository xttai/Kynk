import {android} from './platform'
import {MobileIcon} from './MobileIcon'
import {modes,type Snapshot,type Device} from './Devices'
import {useText} from './i18n'
import {version as appVersion} from '../package.json'

export const nav={
  input:['键鼠转发','key'],audio:['音频转发','audio'],
  devices:['设备管理','phone'],wireless:['无线连接','wifi'],
  settings:['设置','settings'],about:['关于','help']
} as const
export type Page=keyof typeof nav
const sections:Page[][]=[['input','audio'],['devices','wireless'],['settings','about']]
export const keyOf=(d:Device)=>(d.transport_id??0)+':'+d.serial
export const label=(d:Device)=>[d.manufacturer,d.model].filter(Boolean).join(' ')||d.serial
export const eligible=(d:Device)=>(d.transport==='Usb'||d.transport==='Wireless') && d.status==='Online' && d.transport_id!==null
const glyph={wifi:'\ue701',home:'\ue80f',phone:'\ue8ea',audio:'\ue767',settings:'\ue713',refresh:'\ue72c',mouse:'\ue962',key:'\ue765',pc:'\ue7f4',arrow:'\ue76c',check:'\ue73e',play:'\ue768',usb:'\ue88e',help:'\ue946'}
export function Icon({name}:{name:keyof typeof glyph}){return android?<MobileIcon name={name}/>:<i aria-hidden="true">{glyph[name]}</i>}

export function Mark(){
  return <img className="mark" alt="" draggable={false} src={new URL('../../icons/kynk.ico',import.meta.url).href}/>
}

export function Sidebar({page,select,data,playing,controlling}:{page:Page,select:(page:Page)=>void,data?:Snapshot,playing:boolean,controlling:boolean}){
  const t=useText()
  return <aside className="desktop-rail">
    <div className="brand"><Mark/>Kynk</div>
    <nav>{sections.map(pages=><div className="nav-group" key={pages[0]}>
      {pages.map(id=><button key={id} aria-current={page===id?'page':undefined} onClick={()=>select(id)}>
        <Icon name={nav[id][1]}/>{t(nav[id][0])}
        {((id==='audio'&&playing)||(id==='input'&&controlling))&&<span className="dot ok" aria-hidden="true"/>}
      </button>)}
    </div>)}</nav>
    <div className="foot"><span className={'dot '+(data?.mode==='tracking'?'ok':'')}/>ADB · {t(modes[data?.mode??''])}<small>Kynk {appVersion}</small></div>
  </aside>
}
