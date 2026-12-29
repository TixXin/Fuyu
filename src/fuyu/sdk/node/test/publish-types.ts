import { AgentsV1, ControlV1, DbV1, TranscriptV1, definePlugin, view } from '@fuyu-app/plugin'

export default definePlugin<object, string>({
  initial: () => ({}),
  start(_, cx) {
    const key = { agent: 'claudeCode', id: 'sess-1' }
    cx.publish(AgentsV1.states.sessions, [])
    cx.publish([AgentsV1.states.sessions, null], [])
    cx.publish([TranscriptV1.events.appended, key], { pos: 1n, who: 'agent', text: 'done' })
    cx.publish([TranscriptV1.events.stream, key], { streamId: 'turn-1', seq: 1n, phase: 'delta', text: 'hi' })
    cx.publish({ ...TranscriptV1.events.stream, param: key }, { streamId: 'turn-1', seq: 2n, phase: 'done' })
    cx.publish([DbV1.events.changed, { db: 7n }], { db: 7n, tables: [] })

    // @ts-expect-error filtered signal requires a parameter
    cx.publish(TranscriptV1.events.stream, { streamId: 'turn-1', seq: 1n })
    // @ts-expect-error key requires both agent and id
    cx.publish([TranscriptV1.events.stream, { agent: 'claudeCode' }], { streamId: 'turn-1', seq: 1n })
    // @ts-expect-error carrier param on unit signal must be null
    cx.publish({ ...AgentsV1.states.sessions, param: { id: 'x' } }, [])
    // @ts-expect-error carrier key requires both agent and id
    cx.publish({ ...TranscriptV1.events.stream, param: { agent: 'claudeCode' } }, { streamId: 'turn-1', seq: 1n })
    // @ts-expect-error seq must be bigint
    cx.publish([TranscriptV1.events.stream, key], { streamId: 'turn-1', seq: 'bad' })

    const transcripts = cx.service(TranscriptV1)
    cx.run(transcripts.tool_output({ agent: 'claudeCode', id: 'sess-1', callId: 'call-1', maxBytes: 4096 }),
      out => out.found ? out.output ?? '' : '')
    cx.watch(TranscriptV1.events.stream, key, piece => piece.text)
    cx.watch(TranscriptV1.events.appended, key, entry => entry.text)

    const control = cx.service(ControlV1)
    cx.run(control.new_session_options({ device: 'phone-1' }), opts => String(opts.allowed))
    cx.run(control.start_session({
      agent: 'claudeCode', dirId: 'repo', text: 'hello', permissionMode: 'acceptEdits', clientId: 'req-1'
    }), started => started.id ?? '')
  },
  act() {},
  view: () => view.text('')
})
