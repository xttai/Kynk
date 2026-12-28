import {useContext,useEffect,useState} from 'react'
import {English,useText} from './i18n'
import {invoke} from './platform.android'
import {MobileIcon as Icon} from './MobileIcon'

type Service=['pair'|'connect',string]
export type Step=0|1|2

export function AndroidConnect({initial,last,busy,connected,usb}:{
  initial:Step,last?:string,busy:boolean,connected:()=>void,usb:()=>void
}){
  const en=useContext(English)
  const t=useText()
  const tx=(zh:string,english:string)=>en?english:zh
  const [step,setStep]=useState(initial)
  const [services,list]=useState<Service[]>([])
  const [search,scanning]=useState(false)
  const [pending,waiting]=useState(false)
  const [error,fail]=useState('')
  const [paired,mark]=useState(false)
  const [pair,setPair]=useState('')
  const [address,setAddress]=useState(last??'')
  const [code,setCode]=useState('')
  const disabled=pending||busy
  const pairing=step===1
  const entries=services.filter(([kind])=>kind===(pairing?'pair':'connect'))
  const labels=[tx('准备设备','Prepare'),tx('首次配对','Pair'),tx('直接连接','Connect')]
  function go(n:Step){
    if(disabled)return
    setCode('');fail('');setStep(n)
    document.querySelector('article')?.scrollTo(0,0)
  }
  async function scan(){
    scanning(true)
    try{list(await invoke<Service[]>('wireless_services'))}
    catch{list([])}
    finally{scanning(false)}
  }
  useEffect(()=>{if(step)void scan()},[step])
  async function submit(direct?:string){
    if(disabled)return
    const dest=(direct??(pairing?pair:address)).trim()
    if(!/^([0-9]{1,3}\.){3}[0-9]{1,3}:[0-9]{1,5}$/.test(dest)){
      fail(tx('请填写完整的 IP 地址和端口，中间用英文冒号隔开。','Enter the IP and port separated by a colon.'));return
    }
    fail('');waiting(true)
    try{
      await invoke('wireless_action',{operation:pairing?'pair':'connect',address:dest,code:pairing?code:null})
      if(pairing){
        mark(true);setPair('');setAddress(dest.split(':')[0]+':');setStep(2)
        document.querySelector('article')?.scrollTo(0,0)
      }else connected()
    }catch(e){fail(String(e))}
    finally{waiting(false);setCode('')}
  }
  return <>
    <div className="steps" role="group" aria-label={tx('连接步骤','Connection steps')}>
      {labels.map((label,i)=><button key={i} disabled={disabled} aria-current={step===i?'step':undefined}
        onClick={()=>go(i as Step)}><span>{i+1}</span>{label}</button>)}
    </div>
    {!step?<div className="panels">
      <section className="sheet instructions">
        <h2>{tx('先准备被控设备','On the device you want to control')}</h2>
        <p>{tx('只需在主控端安装 Kynk。两台设备接入同一个可信 Wi-Fi。','Install Kynk only on the controller. Use the same trusted Wi-Fi on both devices.')}</p>
        <h3>{tx('打开开发者选项','Enable developer options')}</h3>
        <p>{tx('在设置中打开「关于手机」或「我的设备 → 全部参数与信息」，连续点按版本号 7 次，按系统提示确认。小米请点 OS 或 MIUI 版本。','In Settings, open About phone or My device → Detailed info. Tap Build number seven times and confirm. On Xiaomi, tap the OS or MIUI version.')}</p>
        <h3>{tx('开启无线调试','Enable wireless debugging')}</h3>
        <p>{tx('在「系统」或「更多设置 → 开发者选项」中开启无线调试，允许当前网络，然后点进无线调试页面。','Open Developer options under System or Additional settings. Turn on Wireless debugging, allow this network and open its settings.')}</p>
      </section>
      <div>
        <section className="sheet permission">
          <h2>{tx('允许触摸控制','Allow touch control')}</h2>
          <p>{tx('小米等部分设备还需在「开发者选项」里开启「USB 调试」和「USB 调试（安全设置）」。按系统提示确认，必要时重启并重新打开无线调试。','On some devices including Xiaomi, also enable USB debugging and USB debugging (Security Settings) in Developer options. Follow the prompts. Restart and re-enable wireless debugging if needed.')}</p>
          <p>{tx('没有这个选项可先继续。能看画面却不能触摸时，回到这里检查。调试权限可用于模拟输入，只授权可信设备。','If this option is missing, continue. If video works but touch fails, check here. Debugging allows input control. Authorize trusted devices only.')}</p>
          <button className="primary" disabled={disabled} onClick={()=>go(1)}>{tx('下一步，首次配对','Next · Pair a device')}</button>
          <button className="textAction" disabled={disabled} onClick={()=>go(2)}>{tx('已配对，直接连接','Already paired? Connect')}</button>
        </section>
        <button className="textAction" onClick={usb}><Icon name="usb"/>{tx('使用 USB OTG 连接','Connect over USB OTG')}</button>
      </div>
    </div>:<div className="panels">
      <div>
        <section className="sheet fields">
          {paired&&!pairing&&<strong role="status">{tx('配对成功，请切换到连接端口','Paired. Now use the connection port.')}</strong>}
          <h2>{pairing?tx('输入配对信息','Enter pairing details'):tx('连接已配对设备','Connect a paired device')}</h2>
          <p>{pairing?tx('在被控端点「无线调试 → 使用配对码配对设备」。保持弹窗打开，输入弹窗显示的地址、配对端口和六位码。','On the target, open Wireless debugging → Pair device with pairing code. Keep the dialog open. Enter its address, pairing port and six-digit code.'):
            tx('填写被控端「无线调试」首页的 IP 地址和端口。这里使用连接端口，与配对弹窗里的端口不同。已配对设备列表里有 Kynk 就可以直接连接。','Use the IP and connection port on the main Wireless debugging page. The pairing dialog uses a different port. If Kynk is listed as paired, connect directly.')}</p>
          <form key={step} onSubmit={e=>{e.preventDefault();void submit()}}>
            <label>{pairing?tx('IP 地址和配对端口','IP and pairing port'):tx('IP 地址和连接端口','IP and connection port')}
              <input required autoComplete="off" spellCheck={false} inputMode="url" maxLength={21} placeholder="192.168.1.10:12345"
                value={pairing?pair:address} onChange={e=>(pairing?setPair:setAddress)(e.target.value.replace('：',':'))}/>
            </label>
            {pairing&&<label>{tx('六位配对码','Six-digit pairing code')}
              <input required id="pair-code" type="password" autoComplete="off" inputMode="numeric" maxLength={6} pattern="[0-9]{6}"
                value={code} onChange={e=>setCode(e.target.value.replace(/\D/g,''))}/>
            </label>}
            <button disabled={disabled} className="primary">{pending?tx('正在处理…','Working…'):pairing?tx('配对','Pair'):tx('连接','Connect')}</button>
          </form>
          {error&&<div role="alert">{t(error)}</div>}
          <button className="textAction" disabled={disabled} onClick={()=>go(pairing?2:1)}>
            {pairing?tx('已配对，直接连接','Already paired? Connect'):tx('未配对？使用配对码','New device? Pair with a code')}</button>
        </section>
      </div>
      <div>
        <div className="split near"><h3>{tx('附近的设备','Nearby devices')}</h3>
          <button className="iconAction" aria-label={tx('重新发现','Scan again')} onClick={()=>void scan()} disabled={search||disabled}><Icon name="refresh"/></button>
        </div>
        <section aria-busy={search}>
          {entries.map(([,addr])=><div className="row" key={addr}><div>{addr}<small>{pairing?tx('配对端口','Pairing port'):tx('连接端口','Connection port')}</small></div>
            <button disabled={disabled} onClick={()=>{
              if(pairing){setPair(addr);document.getElementById('pair-code')?.focus()}
              else{setAddress(addr);void submit(addr)}
            }}>{pairing?tx('填写','Use'):tx('连接','Connect')}</button>
          </div>)}
          {!entries.length&&<p className="empty">{search?tx('正在查找…','Searching…'):tx('未发现设备时也可手动填写地址。','You can enter the address even if discovery finds nothing.')}</p>}
        </section>
        <p className="hint">{tx('请先与被控设备核对地址。连接后点「开始控制」，在实时画面上直接操作。退出控制可点悬浮栏的「停止」。','Check the address on the target. Choose Start control and tap the live screen. Use Stop on the floating bar to finish.')}</p>
        <button className="textAction" disabled={disabled} onClick={()=>go(0)}><Icon name="help"/>{tx('查看调试与触控设置','Debugging and touch setup')}</button>
      </div>
    </div>}
  </>
}
