import assert from 'node:assert/strict'
import test from 'node:test'
import {
  CountdownsV1,
  definePlugin,
  page,
  PomodoroV1,
  TimersV1,
  view,
  WorldClocksV1
} from '@fuyu-app/plugin'
import { fake } from '@fuyu-app/plugin/fake'

test('planner contracts call and watch timers, pomodoro, countdowns and world clocks in fake host', async () => {
  const timerItem = {
    id: 't-1',
    kind: 'countdown',
    durationMs: 1500000n,
    elapsedMs: 0n,
    runningSince: 1000n,
    alerted: false,
    owner: '@demo/widget',
    hidden: true
  }
  const pomoStatus = {
    active: true,
    state: 'running',
    phase: 'focus',
    remainingMs: 900000n,
    plannedMs: 1500000n,
    endsAt: 2500000n,
    activeTodoId: 'todo-1',
    activeLabel: 'Ship planner',
    breakDue: null,
    awayPaused: null,
    rounds: 3,
    dailyGoal: 6,
    atMs: 1600000n
  }
  const countdownItem = {
    id: 'ny',
    title: 'New Year',
    date: '2027-01-01',
    effectiveDate: '2027-01-01',
    daysLeft: 4,
    past: false,
    today: false,
    calendar: 'solar',
    pinned: true,
    kind: 'countdown',
    repeat: true,
    repeatRule: { every: 'week', weekdays: [1, 5] }
  }
  const tokyo = {
    id: 'tyo',
    timeZone: 'Asia/Tokyo',
    labelZh: '东京',
    labelEn: 'Tokyo',
    shortCode: 'TYO',
    pinned: true,
    name: null
  }

  const plugin = definePlugin({
    initial: () => ({ summary: '', dueId: '' }),
    start(_, cx) {
      cx.onDispose(cx.watch(TimersV1.events.due, null, due => ({ due: due.timer?.id ?? '' })))
      cx.onDispose(cx.watch(PomodoroV1.events.changed, null, next => ({ rounds: next.rounds ?? 0 })))
      cx.onDispose(cx.watch(CountdownsV1.events.changed, null, list => ({ days: list.items?.[0]?.daysLeft ?? 0 })))
      cx.onDispose(cx.watch(WorldClocksV1.events.changed, null, list => ({ zone: list.cities?.[0]?.shortCode ?? '' })))
      cx.run(
        Promise.all([
          cx.service(TimersV1).start({ kind: 'countdown', durationMs: 1500000n, hidden: true }),
          cx.service(PomodoroV1).status(),
          cx.service(PomodoroV1).today(),
          cx.service(CountdownsV1).primary(),
          cx.service(WorldClocksV1).focused()
        ]),
        ([started, status, today, primary, focused]) => ({
          loaded: [
            started.id,
            status.phase,
            today.focusMinutes,
            primary.item?.id,
            focused.city?.shortCode,
            focused.timeFormat
          ].join(':')
        })
      )
    },
    view: state => view.text(`${state.summary}|${state.dueId}`),
    act(state, event) {
      if ('loaded' in event) state.summary = event.loaded
      else if ('due' in event) state.dueId = event.due
      else if ('rounds' in event) state.summary = `r:${event.rounds}`
      else if ('days' in event) state.summary = `d:${event.days}`
      else if ('zone' in event) state.summary = `z:${event.zone}`
    }
  })

  const host = fake(plugin)
    .serve(TimersV1, {
      start: req => ({ ...timerItem, durationMs: req.durationMs ?? 0n, hidden: Boolean(req.hidden) }),
      list: () => ({ timers: [timerItem], atMs: 1000n })
    })
    .serve(PomodoroV1, {
      status: () => pomoStatus,
      today: () => ({
        date: '2026-12-28',
        rounds: 3,
        dailyGoal: 6,
        focusMinutes: 25,
        shortBreakMinutes: 5,
        longBreakMinutes: 15,
        roundsBeforeLong: 4,
        atMs: 1600000n
      })
    })
    .serve(CountdownsV1, {
      list: () => ({ items: [countdownItem], primaryId: 'ny', sample: false, atMs: 1600000n }),
      primary: () => ({ item: countdownItem, total: 1, sample: false, atMs: 1600000n })
    })
    .serve(WorldClocksV1, {
      cities: () => ({ cities: [tokyo], focusedId: 'tyo', timeFormat: '24', showSeconds: false, atMs: 1600000n }),
      focused: () => ({ city: tokyo, total: 1, timeFormat: '24', showSeconds: false, atMs: 1600000n })
    })
    .start()

  await host.settle()
  host.show(page())
  assert.deepEqual(host.texts(page()), ['t-1:focus:25:ny:TYO:24|'])

  assert.equal(host.emit(TimersV1.events.due, { timer: { ...timerItem, alerted: true }, atMs: 1501000n }), 1)
  assert.deepEqual(host.texts(page()), ['t-1:focus:25:ny:TYO:24|t-1'])

  assert.equal(host.emit(PomodoroV1.events.changed, { ...pomoStatus, rounds: 4 }), 1)
  assert.deepEqual(host.texts(page()), ['r:4|t-1'])

  assert.equal(host.emit(CountdownsV1.events.changed, { items: [{ ...countdownItem, daysLeft: 3 }], primaryId: 'ny', sample: false, atMs: 1700000n }), 1)
  assert.deepEqual(host.texts(page()), ['d:3|t-1'])

  assert.equal(host.emit(WorldClocksV1.events.changed, { cities: [{ ...tokyo, shortCode: 'NYC' }], focusedId: 'tyo', timeFormat: '12', showSeconds: true, atMs: 1800000n }), 1)
  assert.deepEqual(host.texts(page()), ['z:NYC|t-1'])

  host.stop()
})
