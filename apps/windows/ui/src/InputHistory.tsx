import {useEffect,useState} from 'react'
import {links} from './Devices'
import {useText} from './i18n'
import {invoke} from './platform'
import {Icon} from './Shell'

type SessionSummary={
  ended_ms:number,duration_ms:number,version:string,wireless:boolean,
  reason:string,failure:string|null,peak_ms:number|null,wifi:string|null
  recovered?:number,tablet_gaps?:number
}

function RecordRow({record}:{record:SessionSummary}){
  const t=useText()
  const ended=new Date(record.ended_ms)
  return <div className="row" role="listitem">
    <time style={{fontVariantNumeric:'tabular-nums',minWidth:84}}>
      {ended.toLocaleTimeString('en-GB',{hour12:false})}
      <small>{ended.toLocaleDateString('sv-SE')}</small>
    </time>
    <div>
      <strong>{t(record.reason)}</strong>
      {record.failure&&<small>{t(record.failure)}</small>}
      <small>{t(record.wireless?links.Wireless:links.Usb)} · {(record.duration_ms/1000).toFixed(1)} {t('秒')}
        {record.peak_ms!=null&&<> · {t('心跳往返峰值（仅已回复）')} {record.peak_ms.toFixed(1)} ms</>}
      </small>
      {!!record.recovered&&<small>{t('自动恢复')} × {record.recovered} · {t('其中安卓端也检测到停顿')} × {record.tablet_gaps??0}</small>}
      {record.wifi&&<small>{t(record.wifi)}</small>}
    </div>
    <span className="tag">{record.version.replace(/-beta$/, ' beta')}</span>
  </div>
}

export function InputHistory({last}:{last:number|null}){
  const t=useText()
  const [rows,setRows]=useState<SessionSummary[]>()
  const [failed,setFailed]=useState(false)
  useEffect(()=>{
    let live=true
    setFailed(false)
    invoke<SessionSummary[]>('input_history').then(data=>{
      if(live)setRows(data)
    }).catch(()=>{if(live)setFailed(true)})
    return ()=>{live=false}
  },[last])
  return <>
    <p style={{marginBottom:16}}>{t('仅在本机保留最近 50 条记录，不含设备标识和输入内容。')}</p>
    {failed?<div role="alert">{t('无法读取控制记录')}</div>:rows&&(
      rows.length===0?<section>
        <div className="row"><Icon name="history"/><div>{t('暂无控制记录')}
          <small>{t('控制结束后，这里会显示返回原因、心跳延迟和无线低延迟状态。')}</small>
        </div></div>
      </section>:<section role="list" aria-label={t('控制日志')}>
        {rows.map((item,i)=><RecordRow key={item.ended_ms+'-'+i} record={item}/>)}
      </section>
    )}
  </>
}
