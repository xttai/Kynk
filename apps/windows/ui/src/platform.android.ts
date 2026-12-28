declare global {
  interface Window {
    KynkAndroid:{post(id:number,name:string,args:string):void}
    kynkReply:(id:number,reply:{error?:string,value:unknown})=>void
    kynkBack:()=>boolean
  }
}

export const android=true
let next=0
const pending=new Map<number,{resolve:(result:unknown)=>void,reject:(message:string)=>void}>()
document.documentElement.dataset.platform='android'
window.kynkReply=(id,{value,error})=>{
  const job=pending.get(id)
  pending.delete(id)
  if(job)error?job.reject(error):job.resolve(value)
}

export function invoke<T=unknown>(name:string,args:Record<string,unknown>={}):Promise<T>{
  return new Promise<unknown>((resolve,reject)=>{
    const id=++next
    pending.set(id,{resolve,reject})
    window.KynkAndroid.post(id,name,JSON.stringify(args))
  }) as Promise<T>
}
