// Segoe's private-use glyphs are unavailable on Android.
const paths:Readonly<Record<string,string>>={
  audio:'M3 15v-3a9 9 0 1 1 18 0v3M3 14a2 2 0 0 1 2-2h2v8H5a2 2 0 0 1-2-2Zm18 0a2 2 0 0 0-2-2h-2v8h2a2 2 0 0 0 2-2Z',
  pc:'M4 4h16a2 2 0 0 1 2 2v10H2V6a2 2 0 0 1 2-2Zm8 12v4m-5 0h10',
  stop:'M5 5h14v14H5Z',
  video:'M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Zm6 4v8l6-4Z',
  home:'M3 10 12 2l9 8v10a1 1 0 0 1-1 1h-6v-7h-4v7H4a1 1 0 0 1-1-1Z',
  phone:'M6 4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2Zm5 15h2',
  wifi:'M2 8q10-9 20 0M5 12q7-6 14 0M8 16q4-3.5 8 0M12 20h.1',
  settings:'m9 4 1-2h4l1 2 2 1 2 0 2 3-1 2v4l1 2-2 3h-2l-2 1-1 2h-4l-1-2-2-1H5l-2-3 1-2v-4L3 8l2-3h2ZM16 12a4 4 0 1 0-8 0 4 4 0 1 0 8 0',
  help:'M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M9 9a3 3 0 1 1 4 3l-1 1v1m0 3v.1',
  refresh:'M20 10a8.5 8.5 0 1 0 0 5M20 4v6h-6',
  arrow:'m9 5 7 7-7 7',play:'M6 4v16l13-8Z',check:'m4 12 5 5L20 6',
  usb:'M12 19V3m-3 3 3-3 3 3M5 9v4l7 4m7-9v3l-7 4m2 6a2 2 0 1 0-4 0 2 2 0 1 0 4 0',
}
export function MobileIcon({name}:{name:string}){
  return <i aria-hidden="true"><svg viewBox="0 0 24 24" width="1em" height="1em" fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round" strokeLinejoin="round"><path d={paths[name]}/></svg></i>
}
