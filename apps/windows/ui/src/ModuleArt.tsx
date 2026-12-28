function PointerTransfer(){
  return <g>
    <rect x="3" y="10" width="121" height="74" rx="7"/>
    <path d="M63 84v11M40 95h46"/>
    <path d="M16 23l7-1v7h-7zm9-1.3 9-1.2V29h-9zM16 31h7v7l-7-1zm9 0h9v8.5l-9-1.2z" stroke="none" fill="currentColor"/>
    <rect x="155" y="25" width="94" height="70" rx="9"/>
    <path d="M192 88h20" strokeWidth="2.5"/>
    <path d="M0 0l24 14-11 3-5 11z" transform="translate(52 33)" strokeWidth="2.5"/>
    <g stroke="var(--accent)">
      <path d="M84 51h33m44 0h23" strokeDasharray="3 7"/>
      <path d="M132 51h15m-6-6 6 6-6 6"/>
      <path d="M0 0l24 14-11 3-5 11z" transform="translate(193 44)" fill="var(--accent)"/>
    </g>
  </g>
}

function AudioTransfer({toAndroid}:{toAndroid:boolean}){
  return <g className="audio-flow" data-to-android={toAndroid}>
    <g className="audio-phone">
      <rect x="12" y="10" width="46" height="84" rx="9"/>
      <path d="M30 17h10m-11 69h12"/>
      <path d="M23 47v10m6-17v24m6-29v34m6-26v18m6-13v8" stroke="var(--accent)" strokeWidth="3.5"/>
    </g>
    <path className="audio-arrow" d="M73 52h36m-9-9 9 9-9 9" stroke="var(--accent)" strokeWidth="3.5"/>
    <g className="audio-pc">
      <rect x="124" y="12" width="116" height="70" rx="7"/>
      <path d="M182 82v12m-24 0h48"/>
      <path d="M158 42v10m8-16v22m8-28v34m8-41v48m8-34v20m8-25v30m8-20v10" stroke="var(--accent)" strokeWidth="3.5"/>
    </g>
  </g>
}

export function ModuleArt({audio=false,toAndroid=false}:{audio?:boolean,toAndroid?:boolean}){
  return <svg className="module-art" aria-hidden="true" viewBox="0 0 252 104"
    stroke="currentColor" strokeWidth="3" fill="none" strokeLinecap="round" strokeLinejoin="round">
    {audio?<AudioTransfer toAndroid={toAndroid}/>:<PointerTransfer/>}
  </svg>
}
