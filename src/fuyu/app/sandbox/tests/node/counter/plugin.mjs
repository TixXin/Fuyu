let count = 0, zh = false

export default function turn(batch) {
  const out = []
  const done = (id, body) => out.push({ done: { id, body } })
  for (const { start, render, act, stop } of batch) {
    if (start) {
      if (start.protocol !== 1) throw new Error("protocol")
      count = start.state?.count ?? 0
      zh = start.locale.startsWith("zh")
      done(start.id, { serves: [] })
    } else if (render) {
      const label = zh ? "已点 " + count + " 次" : "Clicks " + count
      done(render.id, { button: { label, on: JSON.stringify("add") } })
    } else if (act && JSON.parse(act.act.action) === "add") {
      count++
      out.push({ changed: { surface: act.surface } }, { state: { body: { count } } })
    } else if (stop) {
      done(stop.id, { count, stopped: true })
    }
  }
  return out
}
