import {useState} from 'react'
import {invoke} from './platform.android'
import {MobileIcon as Icon} from './MobileIcon'

type State='idle'|'current'|'available'|'debug'|'ready'|'installer'|'permission'|'signature'|'network'|'invalid'|'failed'|'busy'
type Reply={state:State,version?:string,size?:number}
type Action='check_update'|'download_update'|'install_update'

// Keep progress when navigating between Settings and the dashboard.
export function useAndroidUpdate(english:boolean,busy:boolean){
  const tx=(zh:string,en:string)=>english?en:zh
  const [reply,setReply]=useState<Reply>({state:'idle'})
  const [pending,setPending]=useState<Action>()
  const [retry,setRetry]=useState<Action>('check_update')
  const {state,version,size}=reply
  const actions={
    check_update:tx('检查更新','Check'),
    download_update:tx('下载更新','Download'),
    install_update:tx('安装更新','Install')
  }
  const progress={
    check_update:tx('正在检查 GitHub…','Checking GitHub…'),
    download_update:tx('正在下载并校验…','Downloading and verifying…'),
    install_update:tx('正在验证安装包…','Verifying the APK…')
  }
  const hint={
    idle:tx('手动检查 GitHub 正式版','Check GitHub releases manually'),
    current:tx('已是最新正式版或更高版本','Up to date'),
    available:`v${version} · ${((size??0)/1e6).toFixed(1)} MB`,
    debug:tx('有新版本，但调试版无法直接覆盖为正式版。','Update available. Release builds cannot replace debug builds.'),
    ready:tx('校验通过，安装时需系统确认。','Verified. Confirm installation in Android.'),
    installer:tx('请在系统安装界面确认。取消后可重试。','Confirm in Android. You can retry if canceled.'),
    permission:tx('允许 Kynk 安装应用后，返回并再次点安装。','Allow installs from Kynk, then come back and tap Install.'),
    signature:tx('签名与当前应用不同，已阻止安装。','Signing certificates differ. Installation blocked.'),
    network:tx('无法获取更新，请检查网络和存储空间。','Check your connection and available storage.'),
    invalid:tx('更新信息或安装包校验失败，请重新检查。','Invalid update or APK. Check again.'),
    failed:tx('未能启动安装，请重新检查或查看发布页。','Cannot start installation. Check again or view releases.'),
    busy:tx('请先结束控制、连接或音频转发，再重试。','Finish connecting, control or playback before retrying.')
  }
  const action=state==='available'?'download_update':
    state==='ready'||state==='installer'||state==='permission'?'install_update':
    state==='busy'?retry:'check_update'
  async function run(){
    if(pending||busy)return
    setPending(action)
    setRetry(action)
    try{setReply(await invoke<Reply>(action))}
    catch{setReply({state:'failed'})}
    finally{setPending(undefined)}
  }
  return <>
    <div className="row">
      <div>{tx('版本更新','App updates')}
        <small role="status">{pending?progress[pending]:hint[state]}</small>
      </div>
      <button disabled={busy||!!pending} onClick={()=>void run()}>{actions[action]}</button>
    </div>
    {state!=='idle'&&state!=='current'&&<button className="row" onClick={()=>void invoke('open_releases').catch(()=>setReply({state:'failed'}))}>
      <div>{tx('查看 GitHub 发布说明','View release notes')}{version?' · v'+version:''}</div><Icon name="arrow"/>
    </button>}
  </>
}
