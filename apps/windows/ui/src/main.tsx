import {English,useText} from './i18n'
import {Appearance,useAppearance} from './Appearance'
import {Shortcuts,disabledHint,display,type KeyState} from './Shortcuts'
import {Wireless} from './Wireless'
import {Updates,useUpdates} from './Updates'
import {useEffect, useLayoutEffect, useState} from 'react'
import {createRoot} from 'react-dom/client'
import {invoke} from './platform'
import {links,states,keyOf,label,eligible,type Device,type Snapshot} from './Devices'
import {Sidebar,Mark,Icon,nav,type Page} from './Shell'
import './theme.css'
import './shortcuts.css'
import './motion.css'
import './modules.css'
import {ModuleArt} from './ModuleArt'
import {InputHistory} from './InputHistory'
import type {CSSProperties} from 'react'

const groups=['常规','控制','快捷键','外观']

type InputOptions={developer:boolean,quick:boolean,wake:boolean,root_wifi:boolean,idle_return:boolean,idle_seconds:number}
type InputState=[InputOptions,boolean]
const audioHints={
  off:'无需启动键鼠控制。切回电脑后仍可继续播放。',
  starting:'正在连接安卓音频…',
  playing:'正在电脑上播放。切回电脑或收进托盘后仍会继续。',
  stopping:'正在停止…',
  no_output:'无法打开电脑的默认播放设备，请检查声音设置后重试。',
  unavailable:'无法获取安卓声音，请解锁设备并检查连接后重试。',
  receiver_unavailable:'无法自动连接。请确认安卓端已安装新版 Kynk 并允许后台运行，或在安卓端「音频」页点「手动开启接收」后重试。',
  interrupted:'音频转发已中断，请检查设备连接和电脑音频输出后重试。'
}
const sendHints={
  ...audioHints,
  off:'安卓设备安装新版 Kynk 后，只需打开上方开关，安卓端会自动接收。',
  starting:'正在启动安卓接收端…',
  playing:'正在安卓端播放电脑声音。可在任一端停止。',
  interrupted:'转发已中断。请检查连接和默认播放设备，再打开上方开关。'
}
type AudioPhase=keyof typeof audioHints
type RuntimeStatus={
  adb:Snapshot
  audio:AudioPhase
  audio_to_android:boolean
  audio_mute_warning:boolean
  control:[boolean,string|null,[string,number]|null,string|null,string|null,number|null]
  copy:number
  restore:[string,string,string]
  input:InputState
}

// IPC creates fresh objects even when an idle dashboard hasn't changed.
function reuse<T>(next:T){
  return (previous:T)=>JSON.stringify(previous)===JSON.stringify(next)?previous:next
}
const idleTimes=[10,30,60,120,180,300,600,900,1800,3600,7200]

function IdleTime({seconds,disabled,save}:{seconds:number,disabled:boolean,save:(seconds:number)=>void}){
  const t=useText()
  const [draft,setDraft]=useState<string>()
  const choices=idleTimes.includes(seconds)?idleTimes:[seconds,...idleTimes]
  return <>
    <label className="row"><Icon name="pc"/><div>{t('空闲时长')}</div>
      <select aria-label={t('空闲时长')} disabled={disabled} value={draft===undefined?seconds:'custom'}
        onChange={e=>{
          const value=e.target.value
          if(value==='custom'){setDraft(String(seconds));return}
          setDraft(undefined)
          save(Number(value))
        }}>
        {choices.map(n=><option key={n} value={n}>{n%60===0?n/60+' '+t('分钟'):n+' '+t('秒')}</option>)}
        <option value="custom">{t('自定义时长…')}</option>
      </select>
    </label>
    {draft!==undefined&&<form className="row idle-time" onSubmit={e=>{
      e.preventDefault()
      if(disabled)return
      save(Number(draft))
      setDraft(undefined)
    }}>
      <label htmlFor="idle-seconds">{t('自定义秒数')}<small>{t('10 至 7200 秒')}</small></label>
      <input id="idle-seconds" aria-label={t('自定义秒数')} type="number" min={10} max={7200} step={1} required autoFocus
        disabled={disabled} value={draft} onChange={e=>setDraft(e.target.value)}/>
      <button type="submit" disabled={disabled}>{t('应用')}</button>
      <button type="button" onClick={()=>setDraft(undefined)}>{t('取消')}</button>
    </form>}
  </>
}
type Language='system'|'zh-CN'|'en'
type LanguageState=[Language,boolean]
function App({mode,english,changeLanguage}:{mode:Language,english:boolean,changeLanguage:(value:Language)=>Promise<void>}){
  const [savingLanguage,setSavingLanguage]=useState(false)
  const t=useText()
  const theme=useAppearance()
  const updates=useUpdates()
  const [page,setPage]=useState<Page>('input')
  const [selectingAudioSource,setSelectingAudioSource]=useState(false)
  const [group,setGroup]=useState('常规')
  const [[options,prepared],setInput]=useState<InputState>([{quick:false,wake:true,developer:false,root_wifi:false,idle_return:true,idle_seconds:300},false])
  const {quick,wake,developer,root_wifi,idle_return,idle_seconds}=options
  const [savingInput,setSavingInput]=useState(false)
  function updateInput(next:Partial<InputOptions>){
    setSavingInput(true)
    void action(async()=>setInput(await invoke<InputState>('input_options',{change:{...options,...next}}))).finally(()=>setSavingInput(false))
  }
  useLayoutEffect(()=>{document.querySelector('article')?.scrollTo(0,0)},[page,group])
  const [data,setData]=useState<Snapshot>()
  const [error,setError]=useState('')
  const [bindings,setBindings]=useState<KeyState>()
  const switchOff=bindings?.[0].global_enabled===false
  const [wifiState,setWifiState]=useState<string|null>(null)
  const [lastRequest,setLastRequest]=useState<string|null>(null)
  const [lastSession,setLastSession]=useState<number|null>(null)
  const [logging,setLogging]=useState<boolean>()
  const [savingLog,setSavingLog]=useState(false)
  const [rtt,setRtt]=useState<[string,number]|null>(null)
  const [busy,setBusy]=useState(false)
  const [reconnect,setReconnect]=useState<boolean>()
  const [[lastName,lastAddress,restoreStatus],setRestore]=useState<[string,string,string]>(['','',''])
  const [savingReconnect,setSavingReconnect]=useState(false)
  const restorePanel=<section>
    <label className="row"><Icon name="wifi"/><div>{t("无线自动重连")}<small>{t("启动软件或设备恢复 Wi-Fi 后，尝试连接上次的设备。不会自动接管键鼠或开启复制粘贴。")}</small></div>
      <input type="checkbox" role="switch" checked={reconnect??false} disabled={reconnect===undefined||savingReconnect}
        onChange={e=>{
          const change=e.target.checked
          setSavingReconnect(true)
          void action(async()=>setReconnect(await invoke<boolean>('reconnect',{change}))).finally(()=>setSavingReconnect(false))
        }}/>
    </label>
    <div className="row"><Icon name="phone"/><div>{lastName?t('上次设备 · ')+lastName:t('尚未记住无线设备')}
      <small>{reconnect?t(restoreStatus):t('自动重连已关闭')}</small></div>
      {lastAddress&&<span className="tag">{lastAddress}</span>}</div>
  </section>
  const [tray,setTray]=useState<boolean>()
  const [startup,setStartup]=useState<boolean>()
  const [savingStartup,setSavingStartup]=useState(false)
  useEffect(()=>{
    if(page!=='settings')return
    let active=true
    void invoke<boolean>('autostart',{change:null})
      .then(value=>{if(active)setStartup(value)})
      .catch(e=>{if(active)setError(String(e))})
    return ()=>{active=false}
  },[page])
  const [copy,setCopy]=useState(0)
  const [switching,setSwitching]=useState(false)
  const [audio,setAudio]=useState<AudioPhase>('off')
  const [toAndroid,setToAndroid]=useState(false)
  const [activeDirection,setActiveDirection]=useState(false)
  const [autoMute,setAutoMute]=useState(()=>localStorage.getItem('audio.autoMute')!=='off')
  const [savingMute,setSavingMute]=useState(false)
  const [muteWarning,setMuteWarning]=useState(false)
  const [changingAudio,setChangingAudio]=useState(false)
  const [changing,setChanging]=useState(false)
  const [version,setVersion]=useState<number>()
  const devices=data?.devices??[]
  const current=devices.find(d=>keyOf(d)===data?.selected)
  const available=devices.filter(eligible)
  const target=current??(available.length===1?available[0]:undefined)
  const canStart=target && eligible(target)
  const audioOn=audio==='starting'||audio==='playing'
  const audioBusy=audioOn||audio==='stopping'||changingAudio
  const unsupported=target?.sdk!=null&&target.sdk<30
  const audioHint=!audioBusy&&!canStart?'请先选择已授权的设备':
    !audioBusy&&unsupported?'音频转发需要 Android 11 或更高版本。':(toAndroid?sendHints:audioHints)[activeDirection===toAndroid?audio:'off']
  const audioSwitch=<label className="audio-switch">
    <input type="checkbox" role="switch" aria-label={t('音频转发')} checked={audioOn}
      disabled={changingAudio||savingMute||audio==='stopping'||(!audioOn&&(!canStart||unsupported||switching))}
      onChange={e=>{
        const change=e.target.checked
        setChangingAudio(true)
        setActiveDirection(toAndroid)
        setMuteWarning(false)
        void action(async()=>setAudio(await invoke<AudioPhase>('set_audio',{
          change,key:change&&target?keyOf(target):null,toAndroid,...(change&&toAndroid?{autoMute}:{})
        })))
          .finally(()=>setChangingAudio(false))
      }}/>
    {t(toAndroid?'在安卓上播放电脑声音':'在电脑上播放安卓声音')}
  </label>
  const copySwitch=<label className="row"><Icon name="pc"/><div>{t("双向复制粘贴")} <small>{[t('开启后仅同步新复制的纯文本，可能包含密码或验证码。'),t('正在连接…'),t('正在同步新复制的文字，切回电脑或收进托盘后仍有效。'),t('正在停止…')][copy]}</small>
    <small>{target?label(target)+' · '+t(links[target.transport]):t('请先选择已授权的设备')}{target?.transport==='Wireless'?t('，仅在可信网络开启。'):''}</small>
    </div>
    <input type="checkbox" role="switch" checked={copy===1||copy===2}
      disabled={changing||copy===3||(!copy&&!canStart)}
      onChange={e=>{
        const change=e.target.checked
        setChanging(true)
        void action(async()=>setCopy(await invoke<number>('copy_text',{change,key:target?keyOf(target):null}))).finally(()=>setChanging(false))
      }}/>
  </label>
  async function action(fn:()=>Promise<unknown>){
    setError('')
    try{await fn()}catch(e){setError(String(e))}
  }
  async function start(){
    if(busy||!canStart||!target)return
    await action(()=>invoke('start_control',{key:keyOf(target)}))
  }
  useEffect(()=>{
    void action(async()=>setLogging(await invoke<boolean>('capture_log',{change:null})))
    void action(async()=>{
      setBindings(await invoke<KeyState>('shortcuts',{change:null}))
      setVersion(await invoke<number>('protocol_version'))
      setReconnect(await invoke<boolean>('reconnect',{change:null}))
      setTray(await invoke<boolean>('close_to_tray',{change:null}))
    })
    let live=true
    let timer:number|undefined
    let pending=false
    async function update(){
      window.clearTimeout(timer)
      if(!live||document.hidden||pending)return
      pending=true
      try{
        const {adb,control:[running,notice,latency,power,source,session],audio,audio_to_android,audio_mute_warning,copy,restore,input}=await invoke<RuntimeStatus>('runtime_status')
        if(live){
          setInput(reuse(input));setRestore(reuse(restore));setCopy(copy)
          setAudio(audio)
          setActiveDirection(!!audio_to_android)
          setMuteWarning(!!audio_mute_warning)
          if(audio==='playing'||audio==='starting'||audio==='stopping')setToAndroid(!!audio_to_android)
          setData(reuse<Snapshot|undefined>(adb));setBusy(running);setRtt(reuse(latency))
          setWifiState(power);setLastRequest(source);setLastSession(session??null);if(notice)setError(notice)
        }
      }
      catch(e){if(live)setError(String(e))}
      finally{
        pending=false
        if(live&&!document.hidden)timer=window.setTimeout(update,800)
      }
    }
    document.addEventListener('visibilitychange',update)
    void update()
    return ()=>{live=false;window.clearTimeout(timer);document.removeEventListener('visibilitychange',update)}
  },[])
  const paused=data?.mode==='paused'
  const [adbMessage,showAdbMessage]=useState('')
  async function changeAdb(){
    if(switching)return
    setSwitching(true)
    showAdbMessage('')
    try{
      await action(async()=>{
        showAdbMessage(await invoke<string>('set_adb',{enabled:paused}))
        setData(await invoke<Snapshot>('adb_status'))
      })
    }finally{setSwitching(false)}
  }
  const [refreshId,renew]=useState(0)
  const refresh=()=>{
    renew(id=>id+1)
    void action(()=>invoke('adb_refresh'))
  }
  const stop=()=>void action(()=>invoke('stop_control'))
  return <main>
    <Sidebar page={page} select={index=>{setError('');setSelectingAudioSource(false);setPage(index)}} data={data} playing={audio==='playing'} controlling={busy} logging={logging===true}/>
    <article><div key={page} className="page">
      <header><h1>{t(nav[page][0])}</h1>{(page==='devices'||page==='wireless')&&<button disabled={busy||switching||(paused&&page!=='wireless')} onClick={page==='wireless'?()=>setPage('devices'):refresh} title={page==='wireless'?t("查看设备"):t("重新检测 ADB")}>{page==='wireless'?<>{t("查看设备")}</>:<><span key={refreshId} className={refreshId?"spin-once":""}><Icon name="refresh"/></span>{t("刷新")}</>}</button>}</header>
      {(error||data?.error)&&<div role="alert">{t(error||data?.error)}</div>}
      {page==='audio'&&<div className="tabs manual audio-direction" role="group" aria-label={t('转发方向')}
          style={{'--index':Number(toAndroid)} as CSSProperties}>
        {[false,true].map(reverse=><button key={String(reverse)} disabled={audioBusy&&reverse!==toAndroid}
          aria-pressed={reverse===toAndroid} onClick={()=>{setError('');setToAndroid(reverse)}}>
          {t(reverse?'电脑 → 安卓':'安卓 → 电脑')}
        </button>)}
      </div>}
      {(page==='input'||page==='audio')&&
        <section className="hero module">
          <div>
            <span className="status">
              <span className={'dot '+(canStart?'ok':'')}/>
              {page==='input'&&busy?t('正在切换或控制设备'):canStart?t(links[target.transport])+t(' 已连接')+(page==='input'?t(' · 键鼠在电脑'):''):t('等待选择设备')}
            </span>
            <h2>{target?label(target):available.length>1?t('请选择设备'):t('连接 Android 设备')}</h2>
            <p>{canStart?`Android ${target.release??'—'}　·　API ${target.sdk??'—'}`:t('使用 USB 数据线或通过无线调试连接设备。')}</p>
            <div className="module-actions">
              {page==='audio'?audioSwitch:busy?<button key="stop" className="primary" onClick={stop}>{t("停止控制")}</button>:
              canStart?<button key="start" className="primary"
                onKeyDown={e=>{if(e.repeat&&e.key==='Enter')e.preventDefault()}}
                onClick={e=>{e.currentTarget.blur();void start()}}><Icon name="play"/>{t("开始控制")}</button>:null}
              <button className={canStart?'change-device':'primary'} onClick={()=>{setSelectingAudioSource(page==='audio');setPage('devices')}}>
                {t(canStart?'切换设备':'查看设备')}{canStart&&<Icon name="arrow"/>}
              </button>
            </div>
          </div>
          <ModuleArt audio={page==='audio'} toAndroid={toAndroid}/>
        </section>}
      {page==='input'&&<>
        <h3>{t("控制与同步")}</h3>
        <section>
          <div className="row"><Icon name="key"/><div>{t(switchOff?'仅返回电脑':'切换控制权')}<small>{switchOff?t(disabledHint):bindings?.[1]?t('按一次控制设备，再按一次返回电脑。'):t('请在设置中配置全局快捷键')}</small></div><kbd>{bindings?display(bindings[0].device):'—'}</kbd></div>
          {copySwitch}
        </section>
        <details className="diagnostics">
          <summary>{t("连接诊断")}</summary>
          <div className="telemetry" aria-label={t("连接诊断")}>
            <div>{t("设备通道")}<strong>{canStart?t(links[target.transport]):t('离线')}</strong></div>
            <div>{t("输入通道")}<strong>{busy?t('切换或控制中'):quick&&prepared?t('快速切换就绪'):t('按需建立')}</strong></div>
            <div title={t("输入通道建立后显示最近一次心跳往返时间")}>{t("实时延迟")} · RTT<strong>{rtt&&canStart&&target&&rtt[0]===keyOf(target)?rtt[1].toFixed(1)+" ms":"—"}</strong></div>
            <div>{t("协议")}<strong>UHID · v{version??'—'}</strong></div>
          </div>
          <div className="row"><Icon name="mouse"/><div>{t("鼠标与键盘")}
            <small>{t("仅在你启动后传送输入。首次使用时，Android 可能提示设置实体键盘布局。")}</small>
            {lastRequest&&<small>{t('上次控制请求')} · {t(lastRequest)}</small>}
          </div><span className="tag">{canStart?t(links[target.transport])+' · ':''}UHID</span></div>
          {developer&&root_wifi&&target?.transport==='Wireless'&&<div className="row"><Icon name="settings"/><div>{t("无线低延迟模式（Root）")}</div><span className="tag">{t(wifiState??"切入时检查")}</span></div>}
        </details>
        <p className="note"><Icon name="help"/>{t("启动后请保持控制窗口在前台，切换窗口会自动释放。")}</p>
      </>}
      {page==='history'&&logging&&<InputHistory last={lastSession}/>}
      {page==='devices'&&<>
        <section className="adb-service"><div className="row"><Icon name="usb"/><div>{t("ADB 服务")} <small>{busy||copy||audioBusy?t('请先停止控制、音频转发和双向复制粘贴'):paused?t('检测与自动重连已暂停，重启软件后恢复。'):t('停止会断开使用内置 ADB 的调试会话，并暂停自动重连。')}</small>
          {adbMessage&&<small role="status">{t(adbMessage)}</small>}
          </div><button onClick={()=>void changeAdb()} disabled={switching||busy||!!copy||audioBusy}>{switching?t('处理中…'):paused?t('启动 ADB'):t('停止 ADB')}</button></div></section>
        {!paused&&<p>{t(selectingAudioSource?(toAndroid?'选择已授权的设备播放电脑声音。':'选择已授权的设备作为声音来源。'):"选择一台已授权的设备，再回到键鼠转发开始控制。")}</p>}
        {devices.map(d=>{
          const chosen=keyOf(d)===data?.selected
          return <section className="device" key={keyOf(d)}>
            <div className="row"><Icon name="phone"/><div><b>{label(d)}</b>
            <small>{t(links[d.transport])}　·　{typeof d.status==='string'?t(states[d.status]):d.status.Other}</small></div>
            <button disabled={!eligible(d)||busy} aria-pressed={chosen} onClick={()=>void action(async()=>{
              await invoke('adb_select',{key:keyOf(d)});setPage(selectingAudioSource?'audio':'input');setSelectingAudioSource(false)
            })}>{chosen?t('已选择'):t('选择设备')}</button></div>
            <div className="detail">Android {d.release??'—'}　·　API {d.sdk??'—'}　·　{d.serial}　·　ID {d.transport_id??'—'}</div>
            {d.transport==='Wireless'&&<div className="row"><div>{t("无线连接")}<small>{t("手动断开上次设备将暂停本次重连，也会影响其他 ADB 工具。")}</small></div>
              <button disabled={busy} onClick={()=>void action(()=>invoke('wireless_action',{operation:'disconnect',address:d.serial,code:null}))}>{t("断开连接")}</button></div>}
            {d.diagnostic&&<p role="alert">{t(d.diagnostic)}</p>}
          </section>
        })}
        {!paused&&!devices.length&&<section className="empty">{t("未发现设备")}<p>{t("请开启 USB 调试或从「无线连接」添加设备。")}</p></section>}
        {!!data?.driver_issues.length&&<details><summary>{t("USB 驱动诊断")}</summary>{data.driver_issues.map(v=><p key={v}>{t(v)}</p>)}</details>}
        <p>ADB　{data?.version??'—'}</p><p>{t(data?.last_change)}　 {t("　 本次累计断开")} {data?.disconnected??0}</p>
      </>}
      {page==='wireless'&&<>
        {paused?<button onClick={()=>setPage('devices')}>{t("前往设备管理启动 ADB")}</button>:<Wireless busy={busy} devices={()=>setPage('devices')}/>}
        <details className="guide">
          <summary>{t("首次连接 Android · 手机端设置指南")}</summary>
          <ol>
            <li><b>{t("打开开发者选项")}</b><small>{t("进入「设置 → 关于手机」，连续点按「版本号」7 次。小米设备通常点按「OS 版本」。按手机提示完成验证。")}</small></li>
            <li><b>{t("选择连接方式")}</b><small>{t("在设置中搜索「开发者选项」。USB 连接请打开「USB 调试」，用数据线连接并解锁手机，核对电脑后允许调试。USB 无需无线配对。")}</small></li>
            <li><b>{t("无线配对 · Android 11 及以上")}</b><small>{t("电脑与手机接入同一可信网络。打开「无线调试」，点「使用配对码配对设备」。保持弹窗打开，在下方填写弹窗中的 IP、配对端口和六位码。")}</small></li>
            <li><b>{t("连接并选择设备")}</b><small>{t("配对成功后回到无线调试首页，用「IP 地址和端口」连接。这里的端口通常与配对端口不同。进入「设备管理」选择设备，再回键鼠转发。")}</small></li>
          </ol>
          <p>{t("用完可关闭调试，或在手机的已配对设备中取消授权。")}</p>
        </details>
        <h3>{t("连接偏好")}</h3>{restorePanel}
      </>}
      {page==='audio'&&<>
        <h3>{t('播放设备')}</h3>
        <section>
          <div className="row"><Icon name="phone"/><div>{t(toAndroid?'安卓接收端':'声音来源')}
            <small role="status">{t(audioHint)}{!toAndroid&&target?.sdk===30&&!audioBusy&&t(' · Android 11 请先解锁')}</small>
          </div></div>
          {toAndroid&&<label className="row"><Icon name="pc"/><div>{t('自动静音电脑')}
            <small>{t('安卓开始接收后静音 Windows。停止、断线或关闭此开关时，恢复原来的静音状态。')}</small>
            {muteWarning&&<small role="alert">{t('无法调整电脑静音状态，请检查 Windows 声音设置。')}</small>}
          </div>
            <input type="checkbox" role="switch" aria-label={t('自动静音电脑')} checked={autoMute}
              disabled={savingMute||changingAudio||audio==='stopping'} onChange={e=>{
                const enabled=e.target.checked
                setSavingMute(true)
                void action(async()=>{
                  if(audioOn)await invoke('set_audio_mute',{enabled})
                  setAutoMute(enabled)
                  localStorage.setItem('audio.autoMute',enabled?'on':'off')
                }).finally(()=>setSavingMute(false))
              }}/>
          </label>}
          {toAndroid&&<div className="row"><Icon name="settings"/><div>{t('允许安卓端在后台运行')}
            <small>{t('在安卓端「音频 → 打开 Kynk 应用信息」中，将电池或省电策略设为「无限制」。按主页键切到后台，勿从最近任务中划掉 Kynk。')}</small>
          </div></div>}
          {!toAndroid&&<div className="row"><Icon name="pc"/><div>{t('Windows 默认播放设备')}
            <small>{t('48 kHz · 16 位 · 双声道 PCM')}</small>
          </div></div>}
        </section>
        <p className="note"><Icon name="help"/>{t(toAndroid?'仅转发 Windows 默认播放设备的声音，不使用麦克风。切换设备或断开连接后会停止转发。':'仅转发设备播放的声音，不使用麦克风。切换设备或断开连接后会停止转发。')}</p>
      </>}
      {page==='about'&&<>
        <section className="hero"><div><h2>Kynk</h2><p>Keyboard, mouse &amp; audio</p><p>{t("Windows 与 Android 键鼠、音频转发")}</p></div><Mark/></section>
        <Updates state={updates} blocked={busy||copy!==0||audioBusy||switching}/>
        <h3>{t("应用信息")}</h3><section>
          <div className="row"><div>{t("作者")}</div><strong>xuan_</strong></div>
          <button className="row" title={t("在默认浏览器中打开")} onClick={()=>void action(()=>invoke('open_project'))}>
            <div>{t("GitHub 项目")}</div><span>github.com/xttai/Kynk</span>
            <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M6 3H2.5v10.5H13V10M7 9l6.5-6.5M8.5 2.5h5v5"/>
            </svg>
          </button>
          <div className="row"><div>{t("通信协议")}</div>v{version??'—'}</div>
        </section>
      </>}
      {page==='settings'&&<>
        <div className="tabs" style={{'--index':groups.indexOf(group)} as CSSProperties} role="group" aria-label={t("设置分类")}>
          {groups.map(name=><button key={name} aria-pressed={group===name} onClick={()=>{setGroup(name);document.querySelector("article")?.scrollTo(0,0)}}>{t(name)}</button>)}
        </div>
        {group==='常规'&&<>
        <h3>{english?'Language':'语言'}</h3>
        <section><label className="row"><Icon name="settings"/><div>{english?'Display language':'显示语言 / Language'}</div>
          <select aria-label="Language / 语言" value={mode} disabled={savingLanguage}
            onChange={e=>{
              const next=e.target.value as Language
              setSavingLanguage(true)
              void action(()=>changeLanguage(next)).finally(()=>setSavingLanguage(false))
            }}>
            <option value="system">{english?'Follow Windows':'跟随 Windows'}</option>
            <option value="zh-CN">简体中文</option><option value="en">English</option>
          </select>
        </label></section>
        <h3>{t("启动与托盘")}</h3><section>
          <label className="row"><Icon name="pc"/><div>{t("开机自启动")}<small>{t("登录 Windows 后自动启动 Kynk，驻留在系统托盘，不弹出主窗口。")}</small></div>
            <input type="checkbox" role="switch" checked={startup??false} disabled={startup===undefined||savingStartup}
              onChange={e=>{
                const change=e.target.checked
                setSavingStartup(true)
                void action(async()=>setStartup(await invoke<boolean>('autostart',{change}))).finally(()=>setSavingStartup(false))
              }}/>
          </label>
          <label className="row"><Icon name="pc"/><div>{t("关闭窗口时保留在托盘")}<small>{tray?t('点击 × 隐藏到通知区域，右键托盘图标退出。退出时会停止内置 ADB。'):t('点击 × 将退出软件并停止内置 ADB。')}</small></div>
            <input type="checkbox" role="switch" checked={tray??true} disabled={tray===undefined}
              onChange={e=>{const change=e.target.checked;void action(async()=>setTray(await invoke<boolean>('close_to_tray',{change})))}}/></label>
        </section>
        <h3>{t("连接")}</h3>{restorePanel}
        <h3>{t("开发者模式")}</h3>
        <section><label className="row"><Icon name="settings"/><div>{t("开发者模式")}<small>{t("在控制设置中显示实验性选项。关闭时一并停用这些功能。")}</small></div>
          <input type="checkbox" role="switch" checked={developer} disabled={savingInput||busy} onChange={e=>updateInput({developer:e.target.checked})}/></label></section>
        <h3>{t("诊断")}</h3><section>
        <div className="row"><Icon name="pc"/><div>{t("本机环境")}<small>ADB {data?.version??'—'}</small></div>{t("协议 v")}{version??'—'}</div>
        </section>
        </>}
        {group==='控制'&&<>
          <h3>{t("设备切换")}</h3>
          <section>

            <label className="row"><Icon name="phone"/><div>{t("切入时唤醒屏幕")}<small>{t("仅切换到 Android 时发送唤醒键。锁屏仍需手动解锁。")}</small></div>
              <input type="checkbox" role="switch" checked={wake} disabled={savingInput||busy} onChange={e=>updateInput({wake:e.target.checked})}/></label>
            <label className="row"><Icon name="mouse"/><div>{t('空闲时自动返回电脑')}
              <small>{t('控制安卓时，键鼠在设定时间内没有操作就自动切回 Windows。按住按键或拖动时不会切回。')}</small></div>
              <input type="checkbox" role="switch" aria-label={t('空闲时自动返回电脑')} checked={idle_return}
                disabled={savingInput||busy} onChange={e=>updateInput({idle_return:e.target.checked})}/></label>
            {idle_return&&<IdleTime seconds={idle_seconds} disabled={savingInput||busy} save={idle_seconds=>updateInput({idle_seconds})}/>}
          </section>
          {developer&&<>
          <h3>{t("实验性选项")}</h3>
          <section>
            <label className="row"><Icon name="mouse"/><div>{t("无线低延迟模式（Root）")} <span className="experimental">{t("实验性")}</span><small>{t("仅在无线控制时通过 su 暂时关闭 wlan0 省电。返回或断线后尝试恢复。可能增加耗电，仅在可信设备上授权。")}</small></div>
              <input type="checkbox" role="switch" checked={root_wifi} disabled={savingInput||busy} onChange={e=>updateInput({root_wifi:e.target.checked})}/></label>
            <label className="row"><Icon name="mouse"/><div>{t("快速切换")} <span className="experimental">{t("实验性")}</span><small>{t("提前建立通信通道，可能增加耗电。开始控制时才接入键鼠，返回电脑时断开键鼠。")}</small></div>
              <input type="checkbox" role="switch" checked={quick} disabled={savingInput||busy} onChange={e=>updateInput({quick:e.target.checked})}/></label>
          </section></>}
          <h3>{t("剪贴板")}</h3><section>{copySwitch}</section>
          <p className="note"><Icon name="help"/>{t("按")}  {bindings?display(bindings[0].device):t('切换快捷键')} {t(" 返回电脑。失去焦点会立即停止输入，音频转发和复制粘贴保持原状态。")}</p>
          <h3>{t('诊断')}</h3>
          <section><label className="row"><Icon name="history"/><div>{t('捕获日志')}
            <small>{t('开启后显示「控制日志」并记录返回原因和延迟。关闭后停止记录并隐藏页面，已有记录保留在本机。')}</small></div>
            <input type="checkbox" role="switch" aria-label={t('捕获日志')} checked={logging??false}
              disabled={busy||savingLog||logging===undefined}
              onChange={e=>{
                const change=e.target.checked
                setSavingLog(true)
                void action(async()=>setLogging(await invoke<boolean>('capture_log',{change}))).finally(()=>setSavingLog(false))
              }}/>
          </label></section>
        </>}
        <div hidden={group!=='快捷键'}>{bindings&&<Shortcuts state={bindings} onSaved={setBindings} busy={busy}/>}</div>
        {group==='外观'&&<Appearance {...theme}/>}
      </>}
    </div></article>
  </main>
}
function LanguageRoot(){
  const [language,setLanguage]=useState<LanguageState>()
  const english=language?.[1] ?? false
  useEffect(()=>{
    void invoke<LanguageState>('language',{change:null}).then(setLanguage).catch(()=>setLanguage(['system',!/^zh(-|$)/i.test(navigator.language)]))
  },[])
  useLayoutEffect(()=>{document.documentElement.lang=english?'en':'zh-CN'},[english])
  if(!language)return null
  return <English.Provider value={english}>
    <App mode={language[0]} english={english} changeLanguage={async change=>setLanguage(await invoke<LanguageState>('language',{change}))}/>
  </English.Provider>
}
createRoot(document.getElementById('root')!).render(<LanguageRoot/>)
