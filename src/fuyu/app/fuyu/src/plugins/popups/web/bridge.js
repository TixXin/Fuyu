(() => {
  const post = window.ipc.postMessage.bind(window.ipc)
  const say = message => post(JSON.stringify(message))
  const heard = new Set()
  const waiting = []
  const looks = new Set()
  let look = null
  const fuyu = {
    send(value) {
      const text = JSON.stringify({ send: value === undefined ? null : value })
      if (new TextEncoder().encode(text).length > 262144) throw new RangeError('fuyu.send: over 256 KB')
      post(text)
    },
    on(hear) {
      heard.add(hear)
      for (const value of waiting.splice(0)) hear(value)
      return () => heard.delete(hear)
    },
    onLook(hear) {
      looks.add(hear)
      if (look) hear(look)
      return () => looks.delete(hear)
    },
    get look() { return look }
  }
  const dress = next => {
    look = Object.freeze(next)
    const root = document.documentElement
    if (!root) return
    root.dataset.look = next.dark ? 'dark' : 'light'
    root.style.colorScheme = root.dataset.look
    for (const [name, value] of Object.entries(next.colors)) root.style.setProperty('--fuyu-' + name, value)
    root.style.setProperty('--fuyu-font', next.font)
  }
  const take = message => {
    if (message.look) {
      dress(message.look)
      for (const hear of [...looks]) hear(look)
      return
    }
    if (heard.size === 0) {
      if (waiting.length < 64) waiting.push(message.data)
      return
    }
    for (const hear of [...heard]) hear(message.data)
  }
  Object.defineProperty(window, 'fuyu', { value: Object.freeze(fuyu) })
  Object.defineProperty(window, '__fuyuTake', { value: take })
  look = __LOOK__
  dress(look)
  document.addEventListener('DOMContentLoaded', () => { dress(look); say({ ready: null }) })
  let composed = -Infinity
  window.addEventListener('compositionend', event => { composed = event.timeStamp }, true)
  window.addEventListener('keydown', event => {
    const closes = event.key.toLowerCase() === 'w' && (event.metaKey || event.ctrlKey) && !event.altKey && !event.shiftKey
    if (closes) {
      event.preventDefault()
      say({ close: null })
    }
  }, true)
  window.addEventListener('keydown', event => {
    const isTyping = event.isComposing || event.keyCode === 229 || event.timeStamp - composed < 100
    if (event.key === 'Escape' && !event.defaultPrevented && !isTyping && !event.repeat) say({ close: null })
  })
})()
