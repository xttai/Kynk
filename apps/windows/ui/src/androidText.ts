import {sharedEnglish} from './sharedEnglish'

export const english: Readonly<Record<string,string>> = {
  ...sharedEnglish,
  '请在系统「设置 → 应用 → Kynk」中打开电池设置，允许后台运行。':'Open Settings → Apps → Kynk → Battery and allow background activity.',
  '未能确认锁屏请求，请检查被控端。':'Could not confirm the lock request. Check the remote device.',
  '无法确认是上次的设备，请核对地址后手动连接。':'Could not verify the last device. Check the address and connect manually.',
  '重连失败。请检查无线调试首页的连接端口，通常无需重新配对。':'Check the connection port on the main Wireless debugging page. You usually do not need to pair again.',
  '同步更改系统栏和所有页面':'Applies to system bars and all pages',
  '开启时跟随系统动画设置':'Follow system animation settings',
  '实时画面与触控':'Live screen and touch',
  '首次配对或连接另一台安卓设备':'Pair or connect another Android device',
  '通过无线调试或 USB OTG 连接另一台安卓设备。':'Connect another Android device over wireless debugging or USB OTG.',
  '开始控制后，直接在实时画面上点按、滑动或双指缩放。离开应用即停止控制。':'Tap, swipe or pinch directly on the live screen. Leaving Kynk stops control.',
  '有线连接时，本机需支持 USB OTG。请在对方设备开启 USB 调试，再按两端提示授权。':'For USB, use an OTG host. Enable USB debugging on the target and approve both prompts.',
  '安卓屏幕共享与触控':'Android screen mirroring and touch control',
  'USB 连接失败，请检查 OTG、USB 调试和两端授权。':'Check OTG, USB debugging and both permission prompts.',
  '配对失败，请检查配对端口和六位码。':'Check the pairing port and six-digit code.',
  '连接失败，请检查目标地址、连接端口和配对状态。':'Check the device address, connection port and pairing.',
  '操作失败，请刷新设备后重试。':'Refresh devices and try again.',
  '画面连接中断，请检查设备授权和网络后重试。':'Screen disconnected. Check debugging authorization and the connection, then try again.'
}
