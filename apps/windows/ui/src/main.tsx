import {English,useText} from './i18n'
import {Appearance,useAppearance} from './Appearance'
import {Shortcuts,display,type KeyState} from './Shortcuts'
import {Wireless} from './Wireless'
import {Updates,useUpdates} from './Updates'
import {useEffect, useLayoutEffect, useState} from 'react'
import {createRoot} from 'react-dom/client'
import {invoke} from '@tauri-apps/api/core'
import {links,states,modes,type Device,type Snapshot} from './Devices'
import {version as appVersion} from '../package.json'
import './theme.css'
import './motion.css'
import type {CSSProperties} from 'react'

const groups=['常规','控制','快捷键','外观']

const nav=['控制台','设备管理','无线连接','设置','关于']
const keyOf=(d:Device)=>(d.transport_id??0)+':'+d.serial
const label=(d:Device)=>[d.manufacturer,d.model].filter(Boolean).join(' ')||d.serial
const eligible=(d:Device)=>(d.transport==='Usb'||d.transport==='Wireless') && d.status==='Online' && d.transport_id!==null
const glyph={wifi:'\ue701',home:'\ue80f',phone:'\ue8ea',settings:'\ue713',refresh:'\ue72c',mouse:'\ue962',key:'\ue765',pc:'\ue7f4',arrow:'\ue76c',check:'\ue73e',play:'\ue768',usb:'\ue88e',help:'\ue946'}
function Icon({name}:{name:keyof typeof glyph}){return <i aria-hidden="true">{glyph[name]}</i>}

function Diagram({connected,active=false}:{connected:boolean,active?:boolean}){
  return <svg data-active={active} className="diagram" aria-hidden="true" viewBox="0 0 244 125" fill="none">
    <defs><clipPath id="screen"><rect x="10" y="18" width="123" height="76" rx="4"/></clipPath>
    <clipPath id="phone"><rect x="174" y="37" width="61" height="81" rx="6"/></clipPath></defs>
    <path d="M72 98v13m-24 1h48" stroke="currentColor" strokeWidth="5" strokeLinecap="round"/>
    <rect x="6" y="14" width="131" height="84" rx="7" fill="currentColor"/>
    <g clipPath="url(#screen)"><path fill="#273443" d="M8 15h128v82H8z"/>
      {Array.from({length:18},(_,n)=><path key={n} d={`M0 ${58+n*3} Q 40 ${-10+n*5} 76 ${44+n*3} T150 ${39+n*2}`} stroke="#94bded" opacity={.26+n*.029} strokeWidth="1.5"/>)}
    </g>
    <path className="bridge" d="M141 62h26m-6-6 6 6-6 6" stroke={connected?'var(--accent)':'currentColor'} strokeWidth="2" strokeLinecap="round"/>
    <rect x="171" y="34" width="67" height="87" rx="9" fill="currentColor"/>
    <g clipPath="url(#phone)"><path fill="color-mix(in srgb,var(--accent),black 70%)" d="M174 37h61v81h-61z"/>
      {Array.from({length:19},(_,n)=><path key={n} d={`M165 ${60+n*3} Q 188 ${124+n*2} 208 ${64+n*3} T245 ${60+n*3}`} stroke="var(--accent)" opacity={.33+n*.033} strokeWidth="2"/>)}
    </g>
    <path className="cursor" fill="#fff" stroke="#333" d="M87 47v26l7-6 6 11 5-3-6-11h10z"/>
  </svg>
}

type InputOptions={developer:boolean,quick:boolean,wake:boolean,root_wifi:boolean,idle_return:boolean,idle_seconds:number}
type InputState=[InputOptions,boolean]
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
  const [page,setPage]=useState(0)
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
  const [wifiState,setWifiState]=useState<string|null>(null)
  const [lastRequest,setLastRequest]=useState<string|null>(null)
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
    if(page!==3)return
    let active=true
    void invoke<boolean>('autostart',{change:null})
      .then(value=>{if(active)setStartup(value)})
      .catch(e=>{if(active)setError(String(e))})
    return ()=>{active=false}
  },[page])
  const [copy,setCopy]=useState(0)
  const [changing,setChanging]=useState(false)
  const [version,setVersion]=useState<number>()
  const devices=data?.devices??[]
  const current=devices.find(d=>keyOf(d)===data?.selected)
  const available=devices.filter(eligible)
  const target=current??(available.length===1?available[0]:undefined)
  const canStart=target && eligible(target)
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
    void action(async()=>{
      setBindings(await invoke<KeyState>('shortcuts',{change:null}))
      setVersion(await invoke<number>('protocol_version'))
      setReconnect(await invoke<boolean>('reconnect',{change:null}))
      setTray(await invoke<boolean>('close_to_tray',{change:null}))
    })
    let live=true
    let timer:number
    async function update(){
      await actionStatus()
      if(live)timer=window.setTimeout(update,800)
    }
    async function actionStatus(){
      try{
        const [s,[running,notice,latency,power,source]]=await Promise.all([invoke<Snapshot>('adb_status'),invoke<[boolean,string|null,[string,number]|null,string|null,string|null]>('control_status')])
        const [sync,restore,input]=await Promise.all([invoke<number>('copy_text',{change:null,key:null}),invoke<[string,string,string]>('restore_status'),invoke<InputState>('input_options',{change:null})])
        if(live){setInput(input);setRestore(restore);setCopy(sync);setData(s);setBusy(running);setRtt(latency);setWifiState(power);setLastRequest(source);if(notice)setError(notice)}
      }
      catch(e){if(live)setError(String(e))}
    }
    void update()
    return ()=>{live=false;window.clearTimeout(timer)}
  },[])
  const paused=data?.mode==='paused'
  const [switching,setSwitching]=useState(false)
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
  return <main>
    <aside>
      <div className="brand">Kynk</div>
      <nav style={{'--index':page} as CSSProperties}>{nav.map((n,index)=><button key={n} aria-current={page===index} onClick={()=>{setError('');setPage(index)}}>
        <Icon name={index===0?'home':index===1?'phone':index===2?'wifi':index===3?'settings':'help'}/>{t(n)}</button>)}</nav>
      <div className="foot"><span className={'dot '+(data?.mode==='tracking'?'ok':'')}/>ADB · {t(modes[data?.mode??''])}<small>Kynk {appVersion}</small></div>
    </aside>
    <article><div key={page} className="page">
      <header><h1>{t(nav[page])}</h1>{page<3&&<button disabled={busy||switching||(paused&&page!==2)} onClick={page===2?()=>setPage(1):refresh} title={page===2?t("查看设备"):t("重新检测 ADB")}>{page===2?<>{t("查看设备")}</>:<><span key={refreshId} className={refreshId?"spin-once":""}><Icon name="refresh"/></span>{t("刷新")}</>}</button>}</header>
      {(error||data?.error)&&<div role="alert">{t(error||data?.error)}</div>}
      {page===0&&<>
        <section className="hero">
          <div><span className="status"><span className={'dot '+(canStart?'ok':'')}/>{busy?t('正在切换或控制设备'):canStart?t(links[target.transport])+t(' 已连接')+t(' · 键鼠在电脑'):t('等待选择设备')}</span>
          <h2>{target?label(target):available.length>1?t('请选择设备'):t('连接 Android 设备')}</h2>
          <p>{target?`Android ${target.release??'—'}　·　API ${target.sdk??'—'}　·　${t(links[target.transport])}`:t('使用 USB 数据线或通过无线调试连接设备。')}</p>
          {busy?<button key="stop" className="primary" onClick={()=>void action(()=>invoke('stop_control'))}>{t("停止控制")}</button>:
          canStart?<button key="start" className="primary"
            onKeyDown={e=>{if(e.repeat&&e.key==='Enter')e.preventDefault()}}
            onClick={e=>{e.currentTarget.blur();void start()}}><Icon name="play"/>{t("开始控制")}</button>:
          <button className="primary" onClick={()=>setPage(1)}>{t("查看设备")}</button>}
          </div><Diagram connected={!!canStart} active={busy}/>
        </section>
        <div className="telemetry" aria-label={t("连接诊断")}>
          <div>{t("设备通道")}<strong>{canStart?t(links[target.transport]):t('离线')}</strong></div>
          <div>{t("输入通道")}<strong>{busy?t('切换或控制中'):quick&&prepared?t('快速切换就绪'):t('按需建立')}</strong></div>
          <div title={t("输入通道建立后显示最近一次心跳往返时间")}>{t("实时延迟")} · RTT<strong>{rtt&&canStart&&target&&rtt[0]===keyOf(target)?rtt[1].toFixed(1)+" ms":"—"}</strong></div>
          <div>{t("协议")}<strong>UHID · v{version??'—'}</strong></div>
        </div><h3>{t("控制与同步")}</h3>
        <section>
          <div className="row"><Icon name="mouse"/><div>{t("鼠标与键盘")}
            <small>{t("启动后请保持控制窗口在前台，切换窗口会自动释放。")}</small>
            {lastRequest&&<small>{t('上次控制请求')} · {t(lastRequest)}</small>}
          </div><span className="tag">{canStart?t(links[target.transport])+' · ':''}UHID</span></div>
          {developer&&root_wifi&&target?.transport==='Wireless'&&<div className="row"><Icon name="settings"/><div>{t("无线低延迟模式（Root）")}</div><span className="tag">{t(wifiState??"切入时检查")}</span></div>}
          <div className="row"><Icon name="key"/><div>{t("切换控制权")}<small>{bindings?.[1]?t('按一次控制设备，再按一次返回电脑。'):t('请在设置中配置全局快捷键')}</small></div><kbd>{bindings?display(bindings[0].device):'—'}</kbd></div>
          {copySwitch}
          <button className="row" onClick={()=>setPage(1)}><Icon name="phone"/><div>{t("已发现的设备")}<small>{t("查看授权状态或切换控制目标")}</small></div><span>{devices.length}</span><Icon name="arrow"/></button>
        </section>
        <p className="note"><Icon name="help"/>{t("仅在你启动后传送输入。首次使用时，Android 可能提示设置实体键盘布局。")}</p>
      </>}
      {page===1&&<>
        <section className="adb-service"><div className="row"><Icon name="usb"/><div>{t("ADB 服务")} <small>{busy||copy?t('先停止控制和双向复制粘贴。'):paused?t('检测与自动重连已暂停，重启软件后恢复。'):t('停止会断开使用内置 ADB 的调试会话，并暂停自动重连。')}</small>
          {adbMessage&&<small role="status">{t(adbMessage)}</small>}
          </div><button onClick={()=>void changeAdb()} disabled={switching||busy||!!copy}>{switching?t('处理中…'):paused?t('启动 ADB'):t('停止 ADB')}</button></div></section>
        {!paused&&<p>{t("选择一台已授权的设备，再回到控制台开始控制。")}</p>}
        {devices.map(d=>{
          const chosen=keyOf(d)===data?.selected
          return <section className="device" key={keyOf(d)}>
            <div className="row"><Icon name="phone"/><div><b>{label(d)}</b>
            <small>{t(links[d.transport])}　·　{typeof d.status==='string'?t(states[d.status]):d.status.Other}</small></div>
            <button disabled={!eligible(d)||busy} aria-pressed={chosen} onClick={()=>void action(async()=>{
              await invoke('adb_select',{key:keyOf(d)});setPage(0)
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
      {page===2&&<>
        {paused?<button onClick={()=>setPage(1)}>{t("前往设备管理启动 ADB")}</button>:<Wireless busy={busy} devices={()=>setPage(1)}/>}
        <details className="guide">
          <summary>{t("首次连接 Android · 手机端设置指南")}</summary>
          <ol>
            <li><b>{t("打开开发者选项")}</b><small>{t("进入「设置 → 关于手机」，连续点按「版本号」7 次。小米设备通常点按「OS 版本」。按手机提示完成验证。")}</small></li>
            <li><b>{t("选择连接方式")}</b><small>{t("在设置中搜索「开发者选项」。USB 连接请打开「USB 调试」，用数据线连接并解锁手机，核对电脑后允许调试。USB 无需无线配对。")}</small></li>
            <li><b>{t("无线配对 · Android 11 及以上")}</b><small>{t("电脑与手机接入同一可信网络。打开「无线调试」，点「使用配对码配对设备」。保持弹窗打开，在下方填写弹窗中的 IP、配对端口和六位码。")}</small></li>
            <li><b>{t("连接并选择设备")}</b><small>{t("配对成功后回到无线调试首页，用「IP 地址和端口」连接。这里的端口通常与配对端口不同。进入「设备管理」选择设备，再回控制台。")}</small></li>
          </ol>
          <p>{t("用完可关闭调试，或在手机的已配对设备中取消授权。")}</p>
        </details>
        <h3>{t("连接偏好")}</h3>{restorePanel}
      </>}
      {page===4&&<>
        <section className="hero"><div><h2>Kynk</h2><p>Cross-platform keyboard &amp; mouse sharing</p><p>{t("Keyboard + Link · Windows 与 Android 键鼠共享")}</p></div><Diagram connected={true}/></section>
        <Updates state={updates} blocked={busy||copy!==0||switching}/>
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
      {page===3&&<>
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
          <label className="row"><Icon name="pc"/><div>{t("关闭窗口时保留在托盘")}<small>{tray?t('点击 × 隐藏到通知区域。左键图标恢复窗口，右键可退出软件。'):t('点击 × 将退出软件。')}</small></div>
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
          <h3>{t("复制与粘贴")}</h3><section>{copySwitch}</section>
          <p className="note"><Icon name="help"/>{t("按")}  {bindings?display(bindings[0].device):t('切换快捷键')} {t(" 返回电脑。失去焦点会立即停止输入，复制粘贴独立开关。")}</p>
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
