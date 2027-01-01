import { host, signal } from 'nsh'

export type Look = { dark: boolean, language: 'zh' | 'en', colors: Record<string, string> }

const look = signal(host.params.look as unknown as Look)
host.on('look', next => look.set(next as unknown as Look))

export const fuyu = {
  get look() { return look() },
  send: (value: unknown) => host.post('send', value as never),
  on: (hear: (value: any) => void) => host.on('message', hear),
  close: () => host.post('close'),
}

setTimeout(() => host.post('ready'), 0)
