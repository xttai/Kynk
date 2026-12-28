import {useText} from './i18n'
import {useLayoutEffect,useState} from 'react'
import {android,invoke} from './platform'

const palette=[
  ['蓝色','#0078d4'],['青绿','#008575'],['紫色','#8764b8'],
  ['玫红','#c23976'],['橙色','#e45301'],['绿色','#498205']
]
const system=matchMedia('(prefers-color-scheme: dark)')
function luminance(hex:string){
  return [0.2126,0.7152,0.0722].reduce((sum,w,i)=>{
    const c=parseInt(hex.slice(1+i*2,3+i*2),16)/255
    return sum+w*(c<=0.04045?c/12.92:((c+0.055)/1.055)**2.4)
  },0)
}
export function useAppearance(){
  const [motion,setMotion]=useState(()=>localStorage.getItem('motion')!=='off')
  useLayoutEffect(()=>{
    document.documentElement.dataset.motion=motion?'system':'off'
    localStorage.setItem('motion',motion?'system':'off')
  },[motion])
  const [mode,setMode]=useState(localStorage.getItem('theme')||'system')
  const [accent,setAccent]=useState(()=>{
    const saved=localStorage.getItem('accent')
    // 0.2.1 wrote the default blue even without an explicit choice.
    if(!saved||(!localStorage.getItem('accentVersion')&&saved==='#0078d4'))return '#e45301'
    return /^#[0-9a-f]{6}$/i.test(saved)?saved:'#e45301'
  })
  const [follow,setFollow]=useState(!android&&localStorage.getItem('followAccent')==='true')
  const [windowsColor,setWindowsColor]=useState('#e45301')
  useLayoutEffect(()=>{
    localStorage.setItem('followAccent',String(follow))
    if(!follow)return
    const refresh=()=>void invoke<string>('windows_accent').then(setWindowsColor).catch(console.warn)
    refresh()
    const timer=window.setInterval(refresh,3000)
    return ()=>clearInterval(timer)
  },[follow])
  const [osDark,setOsDark]=useState(system.matches)
  const dark=mode==='system'?osDark:mode==='dark'
  useLayoutEffect(()=>{
    if(android){
      const changed=(e:Event)=>setOsDark((e as CustomEvent<boolean>).detail)
      void invoke<boolean>('system_dark').then(setOsDark)
      window.addEventListener('kynk-dark',changed)
      return ()=>window.removeEventListener('kynk-dark',changed)
    }
    const changed=()=>setOsDark(system.matches)
    system.addEventListener('change',changed)
    return ()=>system.removeEventListener('change',changed)
  },[])
  useLayoutEffect(()=>{
    localStorage.setItem('theme',mode)
    document.documentElement.dataset.mode=dark?'dark':'light'
    void invoke('caption',{dark,motion}).catch(console.warn)
  },[mode,dark,motion])
  useLayoutEffect(()=>{
    localStorage.setItem('accent',accent)
    localStorage.setItem('accentVersion','1')
    // Preserve the chosen hue and adapt the tone to the surface.
    let color=follow?windowsColor:accent
    while(dark?luminance(color)<0.32:luminance(color)>0.16){
      color='#'+[1,3,5].map(i=>{
        const v=parseInt(color.slice(i,i+2),16)
        return Math.round(v*.9+(dark?25.5:0)).toString(16).padStart(2,'0')
      }).join('')
    }
    const style=document.documentElement.style
    style.setProperty('--accent',color)
    style.setProperty('--ink',dark?'#101010':'#fff')
  },[accent,dark,follow,windowsColor])
  return {mode,setMode,accent,setAccent,follow,setFollow,motion,setMotion}
}

export function Appearance({mode,setMode,accent,setAccent,follow,setFollow,motion,setMotion}:ReturnType<typeof useAppearance>){
  const t=useText()
  return <><h3>{t("外观")}</h3><section>
    <label className="row"><div>{t("应用主题")}<small>{t(android?"同步更改系统栏和所有页面":"同步更改标题栏和所有页面")}</small></div>
      <select value={mode} onChange={e=>setMode(e.target.value)}>
        <option value="system">{t("跟随系统")}</option><option value="light">{t("亮色")}</option><option value="dark">{t("暗色")}</option>
      </select>
    </label>
    <label className="row"><div>{t("界面动画")}<small>{t(android?"开启时跟随系统动画设置":"开启时跟随 Windows 动画效果设置")}</small></div>
      <input type="checkbox" role="switch" checked={motion} onChange={e=>setMotion(e.target.checked)}/>
    </label>
    {!android&&<label className="row"><div>{t("使用 Windows 强调色")}<small>{t("跟随「个性化 → 颜色」中的强调色")}</small></div>
      <input type="checkbox" role="switch" checked={follow} onChange={e=>setFollow(e.target.checked)}/>
    </label>}
    {!follow&&<><div className="row"><div>{t("强调色")}<small>{t("随主题调整明暗，保持文字清晰")}</small></div>
      <label className="split">{t("自定义")}<input type="color" value={accent} onChange={e=>setAccent(e.target.value)}/></label>
    </div>
    <div className="swatches">{palette.map(([name,color])=>
      <button key={color} title={t(name)} aria-label={t(name)} aria-pressed={accent===color}
        style={{backgroundColor:color}} onClick={()=>setAccent(color)}/>)}</div>
    </>}
  </section></>
}
