import { mount, Scroll, signal, Text, View } from 'nsh'
import { Input } from 'nsh/base'
import { fuyu } from './fuyu'

const words = fuyu.look.language === 'zh'
  ? { add: '贴上', hint: '写一张便签', remove: '撕掉' }
  : { add: 'Add', hint: 'Write a note', remove: 'Remove' }
const notes = signal<string[]>([])
const most = signal(50)
const draft = signal('')

function add() {
  if (!draft().trim() || notes().length >= most()) return
  fuyu.send({ add: draft() })
  draft.set('')
}

function Note(props: { text: string, at: number }) {
  return (
    <View class="bg-card" style={{ padding: 14, borderRadius: 12, gap: 8 }}>
      <Text class="text-card-foreground">{props.text}</Text>
      <View accessibilityLabel={`${words.remove} ${props.text}`} class="bg-secondary" onPress={() => fuyu.send({ remove: props.at })} style={{ alignSelf: 'flex-start', paddingHorizontal: 8, paddingVertical: 3, borderRadius: 6 }}>
        <Text class="text-muted-foreground">{words.remove}</Text>
      </View>
    </View>
  )
}

mount(() => (
  <Scroll class="bg-background" style={{ flex: 1 }}>
    <View style={{ padding: 20, gap: 12 }}>
      <View style={{ flexDirection: 'row', gap: 8 }}>
        <Input autoFocus accessibilityLabel={words.hint} placeholder={words.hint} value={draft()} onChange={({ value }) => draft.set(value)} onSubmit={add} submitBehavior="submit" class="bg-card text-foreground border-border" style={{ flex: 1, paddingHorizontal: 12, paddingVertical: 8, borderWidth: 1, borderRadius: 8 }} />
        <View accessibilityLabel={words.add} class="bg-primary" onPress={add} style={{ paddingHorizontal: 14, justifyContent: 'center', borderRadius: 8 }}>
          <Text class="text-primary-foreground">{words.add}</Text>
        </View>
      </View>
      <Each of={notes()}>{(note, at) => <Note text={note()} at={at()} />}</Each>
    </View>
  </Scroll>
))

fuyu.on<{ notes: string[], most: number }>(said => {
  notes.set(said.notes)
  most.set(said.most)
})
fuyu.send({ hello: true })
