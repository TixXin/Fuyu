import { error, failure } from './codec.mjs'

export function createAnswers({ images, done, send, diagnostic, live }) {
  const pending = new Set()
  let asking
  return {
    has: id => pending.has(id),
    drop: id => { images.delete(id); pending.delete(id) },
    clear: () => { images.clear(); pending.clear() },
    during(id, work) {
      asking = id
      try { work() }
      finally { asking = undefined }
    },
    give(during, result) {
      if (asking === undefined || during !== asking || pending.has(during)) {
        return diagnostic(failure(error('bad-params', 'answer works once, inside command')))
      }
      pending.add(during)
      images.delete(during)
      Promise.resolve(result).then(text => {
        if (typeof text !== 'string') throw error('bad-params', 'The answer must be text')
        if (!live() || !pending.has(during)) return
        done(during, text)
        pending.delete(during)
      }).catch(e => {
        if (live() && pending.delete(during)) send({ failed: { id: during, failure: failure(e) } })
      })
    }
  }
}
