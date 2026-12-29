import { definePlugin, view } from '@fuyu-app/plugin'

type Action = { kind: 'refresh' } | { kind: 'change', instance: string, revision: string }

export default definePlugin<null, Action>({
  initial: () => null,
  view(_, surface, env) {
    const widget = env.frame.widget
    if (!widget || widget.instance !== surface.instance) return view.text(env.text('legacy'))
    const change: Action = { kind: 'change', instance: widget.instance, revision: String(widget.revision) }
    return view.column([
      view.text(env.text(widget.config.unit === 'F' ? 'fahrenheit' : 'celsius')),
      view.row([
        view.button(env.text('change'), change, { size: 's' }),
        view.button(env.text('refresh'), { kind: 'refresh' }, { size: 's' })
      ], { gap: 's' })
    ], { gap: 's' })
  },
  act(_, action, cx) {
    const widget = cx.env.frame.widget
    if (!widget || widget.instance !== cx.env.widgetInstance) return
    if (action.kind === 'refresh') return cx.redraw()
    if (action.kind !== 'change' || action.instance !== widget.instance) return
    if (action.revision !== String(widget.revision)) return cx.redraw()
    const unit = widget.config.unit === 'F' ? 'C' : 'F'
    cx.updateWidget(widget.instance, widget.revision, { unit })
  }
})
