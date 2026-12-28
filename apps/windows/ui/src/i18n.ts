import {createContext, useContext} from 'react'
import {english} from './en'

export const English = createContext(false)
const prefixes = ['无法记忆无线设备：','已暂停检测，无法确认 ADB 已停止：','无法访问开机启动设置：','标题栏颜色设置失败 ']

export function translate(value?:string|null):string {
  if(!value) return ''
  const key=value.trim()
  if(Object.prototype.hasOwnProperty.call(english,key)) return value.replace(key,()=>english[key])
  for(const prefix of prefixes){
    if(value.startsWith(prefix)) return english[prefix]+translate(value.slice(prefix.length))
  }
  const retry=value.match(/^(.+)，(\d+) 秒后重试$/)
  if(retry) return translate(retry[1])+' · Retrying in '+retry[2]+' s'
  const driver=value.match(/^(.+ · Code \d+ · )(.+?)。请检查数据线、USB 端口及厂商驱动，然后重新检测。$/)
  if(driver) return driver[1]+translate(driver[2])+'. Check the cable, USB port and manufacturer driver, then refresh.'
  return value.replace(/^新增 (\d+) · 断开 (\d+)$/, 'Added $1 · Disconnected $2')
}
const original=(value?:string|null)=>value??''
export function useText(){
  return useContext(English)?translate:original
}
