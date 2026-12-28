import {defineConfig} from 'vite'
import {fileURLToPath} from 'node:url'

const source=(file:string)=>fileURLToPath(new URL('./src/'+file,import.meta.url))

// A separate entry keeps desktop shortcut handling and Tauri IPC out of the APK.
export default defineConfig({
  plugins:[{
    name:'android-entry',
    transformIndexHtml:{order:'pre',handler:html=>html.replace('/src/main.tsx','/src/android.tsx')}
  }],
  resolve:{alias:[
    {find:/^\.\/platform$/,replacement:source('platform.android.ts')},
    {find:/^\.\/en$/,replacement:source('androidText.ts')}
  ]},
  build:{outDir:'../../android/controller/build/ui',emptyOutDir:true,target:'chrome90'}
})
