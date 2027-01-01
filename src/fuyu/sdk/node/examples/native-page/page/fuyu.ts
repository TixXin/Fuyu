/** 由 fuyu plugin build 放在这里，每次打包都会换成新的，不要改。/ Kept up to date by `fuyu plugin build`, do not edit. */
import { host, signal } from 'nsh'

/** 颜色的名字。/ The colour names. */
export type ColorName =
  | 'base' | 'surface' | 'card' | 'popup' | 'text' | 'dim' | 'line' | 'hover'
  | 'accent' | 'on-accent' | 'good' | 'warn' | 'danger' | 'info'

/** 浮屿现在的样子。/ How Fuyu looks now. */
export type Look = {
  dark: boolean
  contrast: boolean
  language: 'zh' | 'en'
  font: string
  colors: Record<ColorName, string>
}

const look = signal(host.params.look as unknown as Look)
host.on<Look>('look', next => look.set(next))

export const fuyu = {
  /** 现在的外观，会变：在界面里直接读，不要先存进常量。/ The look now. It changes, so read it inside your view. */
  get look(): Look { return look() },
  /** 外观换了就叫，返回退订函数。/ Called when the look changes. Returns a function that stops it. */
  onLook: (hear: (look: Look) => void) => host.on<Look>('look', hear),
  /** 发给自己的插件，能转成 JSON 就行，一条不超过 256 KB。/ Sends a JSON value of up to 256 KB to your plugin. */
  send: (value: unknown) => host.post('send', value),
  /** 收插件发来的，返回退订函数。/ Hears what your plugin sends. Returns a function that stops it. */
  on: <T = unknown>(hear: (value: T) => void) => host.on<T>('message', hear),
  /** 关掉这扇窗口。/ Closes this window. */
  close: () => host.post('close')
}

setTimeout(() => host.post('ready'), 0)
