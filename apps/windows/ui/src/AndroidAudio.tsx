import {useContext} from 'react'
import {English} from './i18n'
import {MobileIcon as Icon} from './MobileIcon'

export type PcAudioState='off'|'starting'|'connecting'|'waiting'|'playing'|'expired'|'error'

export function AndroidAudio({phase,busy,toggle,openSettings}:{
  phase:PcAudioState,busy:boolean,toggle:(enabled:boolean)=>void,openSettings:()=>void
}){
  const english=useContext(English)
  const tx=(zh:string,en:string)=>english?en:zh
  const status={
    off:tx('未连接','Not connected'),
    starting:tx('正在准备…','Starting…'),
    connecting:tx('正在连接电脑…','Connecting to PC…'),
    waiting:tx('等待电脑连接','Waiting for PC'),
    playing:tx('正在接收','Connected'),
    expired:tx('等待超时','Timed out'),
    error:tx('连接中断','Disconnected')
  }
  const active=phase==='starting'||phase==='connecting'||phase==='waiting'||phase==='playing'
  const detail={
    off:tx('在电脑端开启转发即可，本机会自动接收。','Start forwarding on your PC. This device will connect automatically.'),
    starting:tx('正在准备本机播放。','Preparing playback.'),
    connecting:tx('电脑已发起转发，正在准备播放。','Your PC started forwarding. Preparing playback.'),
    waiting:tx('请在两分钟内从 Windows 端开启转发。','Start forwarding from Windows within two minutes.'),
    playing:tx('按主页键可在后台播放。用本机媒体音量调节声音。','Press Home to listen in the background. Use the media volume on this device.'),
    expired:tx('手动等待已结束。可从电脑直接发起转发。','Manual listening timed out. You can still start forwarding from the PC.'),
    error:tx('检查连接和本机音频输出，再从电脑开启转发。','Check the connection and audio output, then restart forwarding on your PC.')
  }
  return <div className="panels">
    <div>
      <section className="deviceHero">
        <div className="heroCopy">
          <span className="badge" role="status"><span className={'dot '+(phase==='playing'?'ok':'')}/>{status[phase]}</span>
          <h2>{tx('接收电脑声音','Listen to PC audio')}</h2>
          <p>{detail[phase]}</p>
        </div>
        <svg className="devicesArt" viewBox="0 0 148 138" fill="none" aria-hidden="true">
          <circle cx="74" cy="69" r="66" fill="currentColor" opacity=".07"/>
          <g stroke="currentColor" strokeWidth="4" strokeLinecap="round" strokeLinejoin="round">
            <path d="M27 81V63a47 47 0 0 1 94 0v18"/>
            <rect x="20" y="65" width="23" height="43" rx="10" fill="currentColor" fillOpacity=".17"/>
            <rect x="105" y="65" width="23" height="43" rx="10" fill="currentColor" fillOpacity=".17"/>
            <path d="M56 81v10m9-22v34m9-44v54m9-38v22m9-16v10" strokeWidth="5"/>
          </g>
        </svg>
        <button className={active?'primary':'manualListen'} disabled={busy||phase==='starting'} onClick={()=>toggle(!active)}>
          <Icon name={active?'stop':'audio'}/>{active?tx('停止接收','Stop listening'):tx('手动开启接收','Start listening manually')}
        </button>
      </section>
      <p className="hint">{tx('电脑默认在连接后自动静音，可在 Windows 端关闭。仅接收播放声音，不使用麦克风。','Your PC mutes by default once connected. You can turn this off in Windows. Only playback is shared, never the microphone.')}</p>
      <h3>{tx('保持后台运行','Keep Kynk running in the background')}</h3>
      <section>
        <button className="row" onClick={openSettings} disabled={busy}>
          <Icon name="settings"/><div>{tx('打开 Kynk 应用信息','Open Kynk app info')}
            <small>{tx('进入「电池」或「省电策略」，允许后台运行。若有「无限制」选项，请选中它。',
              'Under Battery or Battery saver, allow background activity. Select Unrestricted if available.')}</small>
          </div><Icon name="arrow"/>
        </button>
        <div className="row"><Icon name="home"/><div>{tx('按主页键切到后台','Use Home to switch apps')}
          <small>{tx('不要退出 Kynk 或从最近任务中划掉它。若系统会自动清理后台，可在最近任务中锁定 Kynk。',
            'Don’t quit Kynk or swipe it away. If your phone clears background apps, lock Kynk in Recents if available.')}</small>
        </div></div>
      </section>
      <p className="hint">{tx('设备离线后接收会停止。重新连接后，在电脑端重新开启转发即可。',
        'Going offline stops playback. After reconnecting, restart forwarding on your PC.')}</p>
    </div>
    <div>
      <h3>{tx('连接 Windows','Connect to Windows')}</h3>
      <section>
        <div className="row"><Icon name="usb"/><div>{tx('在电脑端选择本机','Select this device on your PC')}
          <small>{tx('打开 Windows 版 Kynk，通过 USB 调试或无线调试连接本机并授权。','Open Kynk on Windows. Connect and authorize this device over USB or wireless debugging.')}</small></div></div>
        <div className="row"><Icon name="pc"/><div>{tx('在电脑端开启转发','Start forwarding on your PC')}
          <small>{tx('进入「音频转发 → 电脑 → 安卓」，打开播放开关。本机不用提前打开 Kynk。','Go to Audio forwarding → PC → Android and turn on playback. Kynk can be closed on this device.')}</small></div></div>
        <div className="row"><Icon name="help"/><div>{tx('如果系统阻止自动接收','If Android blocks automatic startup')}
          <small>{tx('点「手动开启接收」，再于两分钟内从电脑重试。','Tap Start listening manually, then retry on your PC within two minutes.')}</small></div></div>
      </section>
    </div>
  </div>
}
