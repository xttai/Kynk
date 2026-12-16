import {useText} from './i18n'
import {useState,useEffect} from 'react'
import {invoke} from '@tauri-apps/api/core'
type Service=['pair'|'connect'|'legacy',string]
const titles={pair:'配对端口',connect:'无线调试',legacy:'传统 TCP'}
export function Wireless({busy,devices}:{busy:boolean,devices:()=>void}){
  const t=useText()
  const [pairMode,setPairMode]=useState(false)
  const [pair,setPair]=useState('')
  const [addr,setAddr]=useState('')
  const [code,setCode]=useState('')
  const [services,list]=useState<Service[]>([])
  const [search,scanning]=useState(false)
  const [pending,waiting]=useState(false)
  const [message,say]=useState('')
  const [failed,setFailed]=useState(false)
  async function scan(){
    scanning(true)
    try{list(await invoke<Service[]>('wireless_services'))}
    catch{list([])}
    finally{scanning(false)}
  }
  useEffect(()=>{void scan()},[])
  async function submit(operation:'pair'|'connect',direct?:string){
    const pairing=operation==='pair'
    waiting(true);say('');setFailed(false)
    try{
      await invoke('wireless_action',{operation,address:(direct??(pairing?pair:addr)).trim(),code:pairing?code:null})
      if(pairing){setPairMode(false);say('配对成功。请使用无线调试首页的连接端口。');void scan()}
      else {devices()}
    }catch(e){say(String(e));setFailed(true)}
    finally{waiting(false);if(pairing)setCode('')}
  }
  return <>
    <div className="split nearby"><h3>{t("附近的服务")} <span>{services.length}</span></h3><button disabled={search} onClick={()=>void scan()}>{search?t('正在发现…'):t('重新发现')}</button></div>
    <section aria-busy={search}>
      {services.map(([kind,address])=><div className="row" key={kind+address}>
        <div>{address}<small>{t(titles[kind])}{kind==='legacy'?t(' · 可能未加密，仅限可信局域网'):''}</small></div>
        {kind==='pair'?<button disabled={pending||busy} onClick={()=>{setPairMode(true);setPair(address);requestAnimationFrame(()=>document.getElementById('pair-code')?.focus())}}>{t("填写配对码")}</button>:
        <button disabled={pending||busy} onClick={()=>{setAddr(address);void submit('connect',address)}}>{t("连接")}</button>}
      </div>)}
      {!services.length&&<p className="empty">{search?t('正在检查本地 mDNS 服务…'):t('未发现服务，可手动填写手机显示的地址。')}</p>}
    </section>
    <p className="network-hint">{t("请让设备接入同一可信网络，并在 Android 开发者选项中开启无线调试。")}</p>
    <div className="tabs manual" data-pair={pairMode} role="group" aria-label={t("手动连接方式")}>
      <button aria-pressed={!pairMode} onClick={()=>{say('');setPairMode(false)}}>{t("手动连接")}</button>
      <button aria-pressed={pairMode} onClick={()=>{say('');setPairMode(true)}}>{t("首次配对")}</button>
    </div>
    {pairMode?
    <section key={String(pairMode)} className="fields">
      <p>{t("点击手机上的「使用配对码配对设备」。已配对的设备可直接连接。")}</p>
      <form onSubmit={e=>{e.preventDefault();void submit('pair')}}>
        <input aria-label={t("配对地址")} placeholder={t("配对 IP:端口")} value={pair} onChange={e=>setPair(e.target.value)} required/>
        <input id="pair-code" className="pin" aria-label={t("六位配对码")} placeholder={t("六位配对码")} type="password" autoComplete="off" inputMode="numeric" maxLength={6} pattern="[0-9]{6}" value={code} onChange={e=>setCode(e.target.value)} required/>
        <button disabled={pending||busy}>{t("配对")}</button>
      </form>
    </section>
    :
    <section key={String(pairMode)} className="fields">
      <p>{t("请使用无线调试首页的「IP 地址和端口」。连接端口通常与配对端口不同。")}</p>
      <form onSubmit={e=>{e.preventDefault();void submit('connect')}}>
        <input aria-label={t("连接地址")} placeholder={t("连接 IP:端口")} value={addr} required onChange={e=>setAddr(e.target.value)}/>
        <button className="primary" disabled={pending||busy}>{t("连接")}</button>
      </form>
      {(addr.endsWith(':5555')||services.some(([k,a])=>k==='legacy'&&a===addr))&&<small>{t("传统 ADB 可能未加密，请只在可信网络使用。")}</small>}
    </section>}
    {(pending||message)&&<div className="feedback" aria-busy={pending} role={failed?'alert':'status'}>{pending?t('正在处理…'):t(message)}
</div>}
  </>
}
