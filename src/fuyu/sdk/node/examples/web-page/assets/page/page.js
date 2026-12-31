const words = fuyu.look.language === 'zh'
  ? { add: '贴上', hint: '写一张便签', remove: '撕掉' }
  : { add: 'Add', hint: 'Write a note', remove: 'Remove' }
const form = document.querySelector('form')
const list = document.querySelector('ol')
form.note.placeholder = form.note.ariaLabel = words.hint
form.querySelector('button').textContent = words.add

fuyu.on(({ notes, most }) => {
  list.replaceChildren(...notes.map((note, at) => {
    const item = document.createElement('li')
    const remove = document.createElement('button')
    remove.textContent = words.remove
    remove.ariaLabel = `${words.remove} ${note}`
    remove.onclick = () => fuyu.send({ remove: at })
    item.append(note, remove)
    return item
  }))
  form.note.disabled = notes.length >= most
})

form.addEventListener('submit', event => {
  event.preventDefault()
  if (form.note.value.trim()) fuyu.send({ add: form.note.value })
  form.reset()
})

fuyu.send({ hello: true })
