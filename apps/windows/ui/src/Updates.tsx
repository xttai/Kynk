import {useState} from 'react'
import {invoke} from '@tauri-apps/api/core'
import {appVersion as version} from './Shell'
import {useText} from './i18n'

type Available={version:string,size:number}
type Phase='idle'|'checking'|'current'|'available'|'downloading'|'ready'|'launching'

// Keep a pending check or download alive when switching pages.
export function useUpdates(){
  const [phase,setPhase]=useState<Phase>('idle')
  const [update,setUpdate]=useState<Available|null>(null)
  const [error,setError]=useState('')
  const pending=phase==='checking'||phase==='downloading'||phase==='launching'
  async function proceed(){
    if(pending)return
    setError('')
    try{
      if(phase==='ready'){
        setPhase('launching')
        await invoke('install_update')
      }else if(phase==='available'){
        setPhase('downloading')
        await invoke('download_update')
        setPhase('ready')
      }else{
        setPhase('checking')
        const next=await invoke<Available|null>('check_update')
        setUpdate(next)
        setPhase(next?'available':'current')
      }
    }catch(e){
      setError(String(e))
      setPhase('idle')
      setUpdate(null)
    }
  }
  async function notes(){
    try{await invoke('open_releases')}catch(e){setError(String(e))}
  }
  return {phase,pending,update,error,proceed,notes}
}

export function Updates({state,blocked}:{state:ReturnType<typeof useUpdates>,blocked:boolean}){
  const t=useText()
  const {phase,pending,update,error,proceed,notes}=state
  const disabled=blocked&&phase==='ready'
  const label={
    idle:'检查更新',checking:'正在检查…',current:'重新检查',available:'下载更新',
    downloading:'正在下载…',ready:'退出并安装',launching:'正在打开安装程序…'
  }[phase]
  const detail={
    idle:'从 GitHub 手动检查最新正式版。',checking:'正在连接 GitHub…',
    current:'已是最新版本。',available:'发现新版本',downloading:'正在下载并校验安装包…',
    ready:'SHA-256 校验通过。安装时将退出 Kynk。',launching:'正在打开安装程序…'
  }[phase]
  return <>
    <h3 className="update-title">{t('软件更新')}
      <button onClick={()=>void notes()} title={t('在默认浏览器中打开')}>{t('发布说明')}<i aria-hidden="true">&#xE8A7;</i></button>
    </h3>
    <section className="updates">
      <div className="row">
        <i aria-hidden="true">&#xE895;</i>
        <div aria-live="polite">
          <strong>Kynk {version}{update?' → '+update.version:''}</strong>
          <small>{t(error||(disabled?'请先停止控制、声音转发和双向复制粘贴':detail))}
            {update&&phase==='available'?' · '+(update.size/1024/1024).toFixed(1)+' MB':''}
          </small>
        </div>
        <button className="primary" disabled={pending||disabled} onClick={()=>void proceed()}>{t(label)}</button>
      </div>
      {pending&&<progress aria-label={t(label)}/>}
    </section>
  </>
}
