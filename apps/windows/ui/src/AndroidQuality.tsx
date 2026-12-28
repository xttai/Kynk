import {useContext,useState} from 'react'
import {English} from './i18n'
import {MobileIcon as Icon} from './MobileIcon'

type Video={maxSize:number,fps:number,mbps:number}
type Settings=Video&{screenOff:boolean,hostAudio:boolean,lockAfterControl:boolean}
const key='android.stream.v1'
const sizes=[800,1024,1280,1600,1920,2560,3200,3840]
const rates=[15,24,30,45,60,90,120]
const presets:Video[]=[
  {maxSize:1280,fps:30,mbps:3},
  {maxSize:1600,fps:45,mbps:5},
  {maxSize:1920,fps:60,mbps:8},
]
const defaults={...presets[1],screenOff:false,hostAudio:true,lockAfterControl:true}

function read():Settings{
  try{
    const saved=JSON.parse(localStorage.getItem(key)??'null')
    if(saved&&sizes.includes(saved.maxSize)&&rates.includes(saved.fps)&&
        Number.isInteger(saved.mbps)&&saved.mbps>=1&&saved.mbps<=32){
      return {maxSize:saved.maxSize,fps:saved.fps,mbps:saved.mbps,
        screenOff:saved.screenOff===true,hostAudio:saved.hostAudio!==false,
        lockAfterControl:saved.lockAfterControl!==false}
    }
  }catch{ /* Ignore damaged settings. */ }
  return defaults
}

export function useQuality(){
  const english=useContext(English)
  const [settings,set]=useState(read)
  const names=english?['Smooth','Balanced','HD']:['流畅','均衡','高清']
  const {maxSize,fps,mbps}=settings
  const index=presets.findIndex(p=>p.maxSize===maxSize&&p.fps===fps&&p.mbps===mbps)
  const name=names[index]??(english?'Custom':'自定义')
  function change(fields:Partial<Settings>){
    const next={...settings,...fields}
    set(next)
    localStorage.setItem(key,JSON.stringify(next))
  }
  return {settings,name,names,index,change}
}

type Quality=ReturnType<typeof useQuality>

export function QualityLink({quality,open}:{quality:Quality,open:()=>void}){
  const english=useContext(English)
  const {maxSize,fps,mbps,screenOff}=quality.settings
  return <section className="qualityLink">
    <button className="row" onClick={open}>
      <Icon name="video"/><div>{english?'Video quality':'画质设置'} · {quality.name}
        {screenOff&&<span className="offBadge">{english?'Screen off, touch on':'息屏继续控制'}</span>}
        <small>{maxSize} px · {fps} fps · {mbps} Mbps</small></div><Icon name="arrow"/>
    </button>
  </section>
}

export function AndroidQuality({quality}:{quality:Quality}){
  const english=useContext(English)
  const tx=(zh:string,en:string)=>english?en:zh
  const {settings,names,index,name,change}=quality
  const {maxSize,fps,mbps,screenOff,hostAudio,lockAfterControl}=settings
  const lock=tx('控制结束后锁屏','Lock remote device after control')
  const power=tx('息屏继续控制','Control with screen off')
  const sound=tx('主控端播放声音','Play audio on this device')
  return <>
    <h3>{tx('画质设置','Video quality')} · {name}</h3>
    <section className="quality">
      <div className="presets" role="group" aria-label={tx('画质预设','Video presets')}>
        {presets.map((preset,i)=><button key={i} aria-pressed={index===i}
          onClick={()=>change(preset)}>{names[i]}</button>)}
      </div>
      <label className="row"><div>{tx('分辨率上限','Resolution limit')}
        <small>{tx('按长边等比缩放','Longest edge, keep aspect ratio')}</small></div>
        <select value={maxSize} onChange={e=>change({maxSize:Number(e.target.value)})}>
          {sizes.map(n=><option key={n} value={n}>{n} px</option>)}
        </select>
      </label>
      <label className="row"><div>{tx('帧率上限','Frame rate limit')}</div>
        <select value={fps} onChange={e=>change({fps:Number(e.target.value)})}>
          {rates.map(n=><option key={n} value={n}>{n} fps</option>)}
        </select>
      </label>
      <label className="row bitrate"><div>{tx('视频码率','Video bitrate')}</div>
        <output>{mbps} Mbps</output>
        <input type="range" min="1" max="32" step="1" value={mbps} aria-label={tx('视频码率','Video bitrate')}
          aria-valuetext={mbps+' Mbps'} onChange={e=>change({mbps:Number(e.target.value)})}/>
      </label>
    </section>
    <p className="hint">{tx('自动保存，下次开始控制时生效。实际画质和帧率受设备与网络限制，卡顿或发热时可选「流畅」。',
      'Saved for the next session. Quality and frame rate depend on both devices and the network. Try Smooth to reduce lag or heat.')}</p>
    <h3>{tx('声音与屏幕','Sound and screen')}</h3>
    <section className="sessionSettings">
      <label className="row"><div>{sound}<small>{hostAudio
        ?tx('下次控制时，被控端的声音将从本机播放。部分应用可能不支持声音转发。',
            'Audio will play here during the next session. Some apps may block audio forwarding.')
        :tx('下次控制时，声音留在被控端播放。','Audio will stay on the remote device during the next session.')}</small></div>
        <input type="checkbox" role="switch" aria-label={sound} checked={hostAudio}
          onChange={e=>change({hostAudio:e.target.checked})}/>
      </label>
      <label className="row"><div>{power}<small>{tx(
        '开始控制后自动熄灭被控端屏幕，画面和触控继续。点「恢复亮屏」可恢复显示。',
        'Turn off the remote display when video starts. Video and touch continue. Tap Restore screen to turn it back on.'
      )}</small></div>
        <input type="checkbox" role="switch" aria-label={power} checked={screenOff}
          onChange={e=>change({screenOff:e.target.checked})}/>
      </label>
      <label className="row"><div>{lock}<small>{tx(
        '停止控制或将 Kynk 完全切到后台时，让被控端休眠。何时锁屏由被控端的系统设置决定。断线后无法发送请求。',
        'Put the remote device to sleep when you stop control or hide Kynk. Its lock delay still applies. The device must be connected.'
      )}</small></div>
        <input type="checkbox" role="switch" aria-label={lock} checked={lockAfterControl}
          onChange={e=>change({lockAfterControl:e.target.checked})}/>
      </label>
    </section>
    <p className="hint">{tx('被控端自然灭屏或锁屏时，点「锁屏时亮屏」唤醒。仍需按系统要求解锁。',
      'Use Wake screen if the remote device sleeps or locks. Unlock it as usual.')}</p>
  </>
}
