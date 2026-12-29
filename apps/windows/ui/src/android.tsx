import {useEffect,useLayoutEffect,useState} from 'react'
import {createRoot} from 'react-dom/client'
import {English,useText} from './i18n'
import {invoke} from './platform.android'
import {Appearance,useAppearance} from './Appearance'
import {MobileIcon as Icon} from './MobileIcon'
import {AndroidMark} from './AndroidMark'
import {links,states,eligible,keyOf,label,type Snapshot} from './Devices'
import {AndroidAudio,type PcAudioState} from './AndroidAudio'
import {useAndroidUpdate} from './AndroidUpdate'
import {AndroidConnect,type Step} from './AndroidConnect'
import {AndroidQuality,QualityLink,useQuality} from './AndroidQuality'
import './theme.css'
import './android.css'

type Status=Snapshot&{
  busy:boolean,pcAudio:PcAudioState,appVersion:string,remember:boolean,tablet:boolean,disableOnExit:boolean,
  lastDevice:{model:string,manufacturer:string,address:string,canVerify:boolean}|null
}

const tabs={
  devices:['设备','Devices','phone'],
  audio:['音频','Audio','audio'],
  connect:['连接','Connect','wifi'],
  settings:['设置','Settings','settings']
} as const
type Page=keyof typeof tabs
const navigation=Object.keys(tabs) as Page[]

function DevicesArt({tablet}:{tablet:boolean}){
  if(!tablet)return <svg className="devicesArt" data-host="phone" viewBox="0 0 172 138" fill="none" aria-hidden="true">
    <circle cx="86" cy="69" r="66" fill="currentColor" opacity=".07"/>
    <circle cx="86" cy="69" r="54" stroke="currentColor" strokeDasharray="3 6" opacity=".4"/>
    <g transform="rotate(7 134 70)">
      <rect x="109" y="25" width="49" height="90" rx="10" fill="var(--surface)" stroke="currentColor" strokeWidth="3"/>
      <rect x="113" y="29" width="41" height="82" rx="7" fill="currentColor" opacity=".19"/>
      <path d="M113 88Q126 64 154 67V105Q154 111 148 111H119Q113 111 113 105Z" fill="currentColor" opacity=".4"/>
      <path d="M129 34h9m-11 72h13" stroke="currentColor" strokeWidth="2.5" strokeLinecap="round"/>
      <circle cx="134" cy="60" r="6" stroke="currentColor" strokeWidth="2.5"/>
    </g>
    <g transform="rotate(-8 44 70)">
      <rect x="13" y="13" width="62" height="113" rx="14" fill="var(--surface)" stroke="currentColor" strokeWidth="3.5"/>
      <rect x="18" y="18" width="52" height="103" rx="9" fill="currentColor"/>
      <path d="M18 92Q38 71 70 78V112Q70 121 61 121H27Q18 121 18 112Z" fill="var(--surface)" opacity=".27"/>
      <path d="M38 24h12m-14 90h16" stroke="var(--surface)" strokeWidth="3" strokeLinecap="round"/>
      <circle cx="44" cy="61" r="13" stroke="var(--surface)" strokeWidth="2.5"/>
      <circle cx="44" cy="61" r="6" fill="var(--surface)"/>
    </g>
    <path d="M83 67h19m-8-9 9 9-9 9" stroke="currentColor" strokeWidth="5" strokeLinecap="round" strokeLinejoin="round"/>
  </svg>
  return <svg className="devicesArt" data-host="tablet" viewBox="0 0 172 138" fill="none" aria-hidden="true">
    <circle cx="91" cy="69" r="67" fill="currentColor" opacity=".06"/>
    <circle cx="91" cy="69" r="51" stroke="currentColor" strokeDasharray="3 6" opacity=".35"/>
    <g transform="rotate(-9 70 72)">
      <rect x="9" y="32" width="117" height="80" rx="11" fill="var(--surface)" stroke="currentColor" strokeWidth="3"/>
      <rect x="15" y="38" width="105" height="68" rx="6" fill="currentColor" opacity=".15"/>
      <path d="M16 87Q48 100 71 72T119 53V100Q119 106 113 106H22Q16 106 16 100Z" fill="currentColor" opacity=".32"/>
      <path d="M16 98Q45 107 77 86T119 70V100Q119 106 113 106H22Q16 106 16 100Z" fill="currentColor" opacity=".35"/>
      <circle cx="65" cy="70" r="11" stroke="currentColor" strokeWidth="2"/><circle cx="65" cy="70" r="4" fill="currentColor"/>
    </g>
    <g transform="rotate(8 132 82)">
      <rect x="104" y="33" width="52" height="95" rx="10" fill="var(--surface)" stroke="currentColor" strokeWidth="3"/>
      <rect x="108" y="37" width="44" height="87" rx="7" fill="currentColor" opacity=".92"/>
      <path d="M108 104Q126 62 152 67V117Q152 124 145 124H115Q108 124 108 117Z" fill="var(--surface)" opacity=".26"/>
      <path d="M124 42h12m-13 76h14" stroke="var(--surface)" strokeWidth="2.5" strokeLinecap="round"/>
    </g>
  </svg>
}

function App({english,language,change}:{english:boolean,language:string,change:(value:string)=>void}){
  const t=useText()
  const appearance=useAppearance()
  const quality=useQuality()
  const [page,setPage]=useState<Page>('devices')
  const [data,setData]=useState<Status>()
  const [error,setError]=useState('')
  const [pending,setPending]=useState(false)
  const [step,setStep]=useState<Step>(0)
  const tx=(zh:string,en:string)=>english?en:zh
  const last=data?.lastDevice
  const title=(id:Page)=>tabs[id][english?1:0]
  const exitOption=tx('退出时关闭被控端无线调试','Turn off wireless debugging on exit')
  function connect(next:Step){setStep(next);go('connect')}
  const busy=pending||!!data?.busy
  const update=useAndroidUpdate(english,busy)
  const devices=data?.devices??[]
  const online=devices.filter(eligible)
  const target=online.find(d=>keyOf(d)===data?.selected)??(online.length===1?online[0]:undefined)
  function go(next:Page){setPage(next);setError('')}
  async function refresh(){
    try{
      const info=await invoke<Status>('runtime_status')
      setData(prev=>JSON.stringify(prev)===JSON.stringify(info)?prev:info)
      if(info.error)setError(info.error)
    }catch(e){setError(String(e))}
  }
  async function run(name:string,args:Record<string,unknown>,next?:Page){
    if(busy)return
    setPending(true);setError('')
    try{
      await invoke(name,args)
      if(next!==undefined)setPage(next)
      await refresh()
    }catch(e){setError(String(e))}
    finally{setPending(false)}
  }
  useLayoutEffect(()=>{
    document.querySelector('article')?.scrollTo(0,0)
    window.kynkBack=()=>{if(page==='devices')return false;go('devices');return true}
  },[page])
  useEffect(()=>{
    void refresh()
    const visible=()=>{if(!document.hidden)void refresh()}
    document.addEventListener('visibilitychange',visible)
    window.addEventListener('kynk-status',refresh)
    return ()=>{
      window.removeEventListener('kynk-status',refresh)
      document.removeEventListener('visibilitychange',visible)
    }
  },[])
  useEffect(()=>{
    if(page!=='devices'||busy)return
    // Native playback transitions are pushed to the visible WebView.
    const timer=setInterval(()=>{if(!document.hidden)void refresh()},5000)
    return ()=>clearInterval(timer)
  },[page,busy])

  const action=target?tx('开始控制','Start control'):online.length?tx('选择设备','Select a device'):
    last?.canVerify?tx('重新连接','Reconnect'):last?tx('手动连接','Connect manually'):tx('添加设备','Add device')
  const items=devices.length>0
  useEffect(()=>{void invoke('language',{english})},[english])
  return <main>
    <aside>
      <div className="brand"><AndroidMark/>Kynk</div>
      <nav>{navigation.map(id=><button key={id} aria-current={page===id?'page':undefined}
        onClick={()=>{if(page!==id){if(id==='connect')connect(last||items?2:0);else go(id)}}}>
        <span><Icon name={tabs[id][2]}/></span>{title(id)}
      </button>)}</nav>
    </aside>
    <article><div key={page} className="page">
      <header><h1>{page==='devices'?<><span className="phoneBrand"><AndroidMark/>Kynk</span><span className="tabTitle">{tx('我的设备','My devices')}</span></>:title(page)}</h1>
        {page==='devices'&&<button className="iconAction" aria-label={t('刷新')} disabled={busy} onClick={()=>void run('adb_refresh',{})}><Icon name="refresh"/></button>}
      </header>
      {error&&<div role="alert">{t(error)}
        {last&&page!=='audio'&&<button className="textAction" onClick={()=>connect(2)}>{tx('更新地址或端口','Update address or port')}</button>}
      </div>}
      {page==='devices'&&<div className="panels home">
        <div>
          <section className="deviceHero">
            <div className="heroCopy">
              <span className="badge"><span className={'dot '+(target?'ok':'')}/>
                {target?t(links[target.transport])+' · '+t('已连接'):online.length?tx('已连接','Connected'):last?tx('上次连接','Last connected'):tx('尚未连接','Not connected')}</span>
              <h2>{target?label(target):online.length?tx('选择设备','Choose a device'):last?[last.manufacturer,last.model].filter(Boolean).join(' '):tx('连接另一台安卓设备','Connect another Android device')}</h2>
              <p>{target?'Android '+target.release+' · '+t('实时画面与触控'):online.length?tx('在设备列表中选择控制目标。','Select a target in the device list.'):last?last.address:tx('在这里查看它的画面，直接触摸操作。','See its screen here and control it by touch.')}</p>
            </div>
            <DevicesArt tablet={data?.tablet??Math.min(screen.width,screen.height)>=600}/>
            <button className="primary" disabled={!data||busy} onClick={()=>{
              if(target)void run('start_control',{key:keyOf(target),english,...quality.settings})
              else if(online.length)document.getElementById('devices')?.scrollIntoView({block:'start'})
              else if(last?.canVerify)void run('reconnect',{},'devices')
              else connect(last?2:0)
            }}>
              <Icon name={target?'play':last?'refresh':'wifi'}/>{busy?tx('正在处理…','Working…'):action}
            </button>
          </section>
          <QualityLink quality={quality} open={()=>go('settings')}/>
          {target&&<p className="hint">{quality.settings.hostAudio?tx('声音从主控端播放。','Audio plays here. '):tx('声音从被控端播放。','Audio plays on the remote device. ')}
            {tx('小窗可见时可切换其他应用，完全转入后台会停止控制。','Control continues in a visible floating window and stops when Kynk is hidden.')}
            {quality.settings.lockAfterControl&&tx('控制结束后会请求被控端锁屏。',' Kynk will ask the remote device to lock when control ends.')}</p>}
          {items&&<><h3 id="devices">{tx('可用设备','Available devices')}</h3><section>
            {devices.map(d=>{
              const chosen=keyOf(d)===data?.selected
              return <div className="deviceItem" key={keyOf(d)}>
                <div className="row"><Icon name={d.transport==='Usb'?'usb':'phone'}/><div><b>{label(d)}</b>
                  <small>{eligible(d)?d.serial:t(links[d.transport])+' · '+(typeof d.status==='string'?t(states[d.status]):d.status.Other)}</small></div>
                  {eligible(d)?chosen?
                    <button disabled={busy} onClick={()=>void run('wireless_action',{operation:'disconnect',address:d.serial})}>{tx('断开','Disconnect')}</button>:
                    <button disabled={busy} onClick={()=>void run('adb_select',{key:keyOf(d)},'devices')}>{tx('选择','Select')}</button>:
                    <button disabled={busy} onClick={()=>void run('usb_connect',{address:d.serial},'devices')}>{tx('连接','Connect')}</button>}
                </div>
              </div>
            })}
          </section></>}
        </div>
        <div>
          <h3>{tx('连接方式','Connection options')}</h3>
          <section>
            <button className="row" onClick={()=>connect(2)}><Icon name="wifi"/><div>{tx('已配对，直接连接','Connect a paired device')}
              <small>{tx('查找附近的设备或输入连接端口','Find nearby devices or enter a port')}</small></div><Icon name="arrow"/></button>
            <button className="row" onClick={()=>connect(0)}><Icon name="help"/><div>{tx('首次使用指南','Getting started')}
              <small>{tx('开启调试、授权触控、配对与连接','Debugging, touch permissions and pairing')}</small></div><Icon name="arrow"/></button>
          </section>
          <details className="usbGuide" id="usb"><summary>{tx('使用 USB OTG 连接','Connect with USB OTG')}</summary>
            <p>{t('有线连接时，本机需支持 USB OTG。请在对方设备开启 USB 调试，再按两端提示授权。')}</p>
            <p>{tx('用数据线连接，在可用设备中点「连接」。只有主控端需要安装 Kynk。','Connect the cable and tap Connect under Available devices. Only the host needs Kynk.')}</p>
          </details>
        </div>
      </div>}
      {page==='audio'&&<AndroidAudio phase={data?.pcAudio??'off'} busy={busy||!data}
        openSettings={()=>void run('open_app_settings',{})}
        toggle={enabled=>void run('pc_audio',{enabled,english})}/>}
      {page==='connect'&&<AndroidConnect initial={step} last={last?.address} busy={busy}
        connected={()=>{go('devices');void refresh()}} usb={()=>{
          go('devices');requestAnimationFrame(()=>{const el=document.getElementById('usb') as HTMLDetailsElement|null
          if(el){el.open=true;el.scrollIntoView({block:'center'})}})
        }}/>}
      {page==='settings'&&<div className="panels preferences">
        <div>
          <AndroidQuality quality={quality}/>
        </div>
        <div>
          <h3>{tx('设备与连接','Devices and connections')}</h3>
          <section>
            <label className="row"><div>{tx('记住上次连接的设备','Remember last device')}
              <small>{tx('仅保存在本机。关闭后清除无线连接记录。','Saved locally. Turn off to clear your last wireless connection.')}</small></div>
              <input type="checkbox" role="switch" checked={!!data?.remember} disabled={!data||busy}
                onChange={e=>void run('remember_device',{enabled:e.target.checked})}/></label>
            {last&&<div className="row"><div>{last.model}<small>{last.address}</small></div>
              <button disabled={busy} onClick={()=>void run('forget_device',{})}>{tx('忘记设备','Forget')}</button></div>}
            <label className="row"><div>{exitOption}<small>{tx(
              '正常退出时关闭当前无线设备的系统无线调试，其他调试连接也会断开。下次需手动开启。停止控制或切到后台不触发。',
              'Quitting turns off wireless debugging on the selected wireless device and disconnects other debugging clients. Re-enable it manually next time. Stopping control or switching apps won’t trigger this.'
            )}</small></div>
              <input type="checkbox" role="switch" aria-label={exitOption} checked={!!data?.disableOnExit} disabled={!data||busy}
                onChange={e=>void run('disable_wireless_on_exit',{enabled:e.target.checked})}/></label>
            <button className="row" onClick={()=>connect(0)}><div>{tx('首次使用与触控权限','Setup and touch permissions')}</div><Icon name="arrow"/></button>
          </section>
          <h3>{tx('语言','Language')}</h3>
          <section><label className="row"><div>{english?'Display language':'显示语言 / Language'}</div>
            <select aria-label="Language / 语言" value={language} onChange={e=>change(e.target.value)}>
              <option value="system">{t('跟随系统')}</option>
              <option value="zh-CN">简体中文</option><option value="en">English</option>
            </select>
          </label></section>
          <Appearance {...appearance}/>
          <h3>{tx('关于','About')}</h3>
          <section>
            <button className="row" onClick={()=>void run('open_project',{})}><AndroidMark/><div>Kynk · {data?.appVersion}<small>xuan_ · GitHub</small></div><Icon name="arrow"/></button>
            {update}
            <div className="row"><div>scrcpy 4.0<small>Genymobile · Romain Vimont</small></div>Apache 2.0</div>
          </section>
          <button className="quitKynk" disabled={busy} onClick={()=>void invoke('exit_app')}>{tx('退出 Kynk','Quit Kynk')}</button>
        </div>
      </div>}
    </div></article>
  </main>
}

function Root(){
  const [language,set]=useState(()=>JSON.parse(localStorage.getItem('language')??'null')??'system')
  const english=language==='system'?!/^zh(-|$)/i.test(navigator.language):language==='en'
  useLayoutEffect(()=>{document.documentElement.lang=english?'en':'zh-CN'},[english])
  return <English.Provider value={english}><App english={english} language={language} change={next=>{
    localStorage.setItem('language',JSON.stringify(next));set(next)
  }}/></English.Provider>
}
createRoot(document.getElementById('root')!).render(<Root/>)
