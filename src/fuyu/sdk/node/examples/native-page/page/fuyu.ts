import { host } from 'nsh'

export type Look = { dark: boolean, language: 'zh' | 'en', colors: Record<string, string> }

export const fuyu = {
  look: host.params.look as unknown as Look,
  send: (value: unknown) => host.post('send', value as never),
  on: (hear: (value: any) => void) => host.on('message', hear),
  close: () => host.post('close'),
}

setTimeout(() => host.post('ready'), 0)
