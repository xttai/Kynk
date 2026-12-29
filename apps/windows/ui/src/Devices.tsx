


export const links = {Usb:'USB', Wireless:'无线 ADB', Local:'本机虚拟端点', Unknown:'链路待确认'}
export const states = {Online:'已授权 · 在线', Unauthorized:'等待授权', Offline:'离线'}
export const modes = {paused:'检测已暂停',tracking:'实时跟踪', polling:'轮询中', error:'服务异常', '':'正在检测'}
export type Device = {
  serial:string
  transport_id:number|null
  transport:keyof typeof links
  status:keyof typeof states|{Other:string}
  model:string|null
  manufacturer:string|null
  release:string|null
  sdk:number|null
  diagnostic:string|null
}
export const keyOf=(d:Device)=>(d.transport_id??0)+':'+d.serial
export const label=(d:Device)=>[d.manufacturer,d.model].filter(Boolean).join(' ')||d.serial
export const eligible=(d:Device)=>(d.transport==='Usb'||d.transport==='Wireless') && d.status==='Online' && d.transport_id!==null

export type Snapshot = {
  mode:keyof typeof modes
  version:string|null
  devices:Device[]
  driver_issues:string[]
  selected:string|null
  error:string|null
  disconnected:number
  last_change:string|null
}
