import { expect, test } from 'claude-code/testing'

const BAND = {
  plugin: 'trk-issues',
  component: 'AbovePrompt',
  props: { hasSurvey: false, isCollapsed: false, isWorking: false, maxRows: 20, bodyColumns: 100, scroll: { offset: 0, bodyRows: 20 }, view: {} },
} as const

/** An answer of `trk strip`. What belongs into it is checked in tests/suite/strip.rs. */
const EXPORT = { heading: 'trk · 0 of 1 done · 1 in progress', lines: [{ stage: 'working', text: '◼ PAY-12 Export' }], more: null, working: ['PAY-12'] }
const NOTHING = { heading: null, lines: [], more: null, working: [] }

const entered: any[] = []

/** Stands for the engine: a session, and a trk that gives this answer. */
const engine = (on: any, answer: (argv: string[], env: Record<string, string>) => unknown, exitCode = 0) => {
  on('session.id', () => ({ value: 's1' }))
  on('session.start', (_: unknown, e: any) => ({ cwd: e.cwd }))
  on('turn.complete', () => ({ text: '' }))
  on('prompt.submit', (_: unknown, e: any) => (entered.push(e), { text: e.text }))
  on('tool.call', () => ({ result: { stdout: 'ok' } }))
  on('process.run', (_: unknown, e: any) => ({ value: { exitCode, stderr: '', stdout: JSON.stringify(answer([...e.argv], e.init?.env ?? e.env)) } }))
}

declare function setTimeout(run: (value?: unknown) => void, ms: number): unknown

/** The look runs beside the event that caused it, so that nobody waits for it. */
const settled = () => new Promise(resolve => setTimeout(resolve, 20))

const usage = (input: number, written: number, cached: number, output: number) => ({
  model: 'm', input_tokens: input, cache_creation_input_tokens: written, cache_read_input_tokens: cached, output_tokens: output,
})

const steps = (on: any, answers: unknown[]) =>
  on('turn.step', async function* (_: unknown, e: any) {
    return { turnId: e.turnId, index: e.index, answer: '', toolUses: [], stopReason: 'tool_use', usage: answers.shift() }
  })

const step = async ($: any, index: number, agentId?: string) => {
  const stream = $.turn.step({ turnId: 't', index, model: 'm', messageCount: 1, ...(agentId ? { agentId } : {}) })
  while (!(await stream.next()).done);
}

test('CT-10: what the session has used is told to trk before its command runs, and only then', async ($, on) => {
  const order: string[] = []
  let isBusy = true
  on('session.id', () => ({ value: 's1' }))
  on('process.run', (_: unknown, e: any) => {
    if (e.argv[1] !== 'spent') return { value: { exitCode: 0, stderr: '', stdout: JSON.stringify(NOTHING) } }
    order.push(e.argv.slice(2).join(' '))
    const exitCode = isBusy ? 2 : 0
    isBusy = false
    return { value: { exitCode, stderr: '', stdout: '' } }
  })
  on('tool.call', (_: unknown, e: any) => (order.push(e.command), { result: { stdout: 'ok' } }))
  steps(on, [usage(5, 100, 1000, 20), usage(1, 10, 2000, 30), null])
  await step($, 0)
  await $.tool.call({ tool: 'Bash', command: 'ls' })
  await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await step($, 1, 'helper')
  await step($, 2)
  // The first report failed, so its numbers come with the next one.
  await $.tool.call({ tool: 'Bash', command: 'trk finish 1 done' })
  await $.tool.call({ tool: 'Bash', command: 'trk ls' })
  expect(order).toEqual(['ls', '--input 105 --cached 1000 --output 20', 'trk next', '--input 116 --cached 3000 --output 50', 'trk finish 1 done', 'trk ls'])
  await settled()
})

test('CT-10: nothing is counted if a person has switched it off', { options: { tokens: false } }, async ($, on) => {
  const calls: string[] = []
  on('session.id', () => ({ value: 's1' }))
  on('process.run', (_: unknown, e: any) => (calls.push(e.argv[1]), { value: { exitCode: 0, stderr: '', stdout: '[]' } }))
  on('tool.call', () => ({ result: { stdout: 'ok' } }))
  steps(on, [usage(5, 100, 1000, 20)])
  await step($, 0)
  await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await settled()
  expect(calls).toEqual(['strip'])
})

const START = { cwd: '/', surface: 'terminal', isInteractive: true } as const

test('CT-01: the strip is drawn as trk has put it together, and goes away and comes back with it', async ($, on) => {
  const calls: string[][] = []
  let strip: unknown = {
    heading: 'trk · PAY-8 waits for you',
    lines: [{ stage: 'asked', text: '! PAY-8 Rounding' }, { stage: 'finished', text: '✔ PAY-3 Currency' }],
    more: '… +1 done',
    working: [],
  }
  engine(on, argv => (calls.push(argv), strip))
  await $.session.start(START)
  await settled()
  for (const surface of ['terminal', 'desktop'] as const) {
    const ui = await $.ui.mount({ ...BAND, surface })
    for (const text of [/^trk · PAY-8 waits for you$/, /^! PAY-8 Rounding$/, /^✔ PAY-3 Currency$/, /^… \+1 done$/]) {
      expect((await ui.find({ type: 'Text', text }))?.text).toBeDefined()
    }
    await ui.unmount()
  }
  expect(calls).toEqual([['trk', 'strip', '--view', '']])
  const heading = async () => {
    await $.tool.call({ tool: 'Bash', command: 'trk next' })
    await settled()
    const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
    const found = await ui.find({ type: 'Text', text: /trk|PAY/ })
    await ui.unmount()
    return found?.text
  }
  strip = NOTHING
  expect(await heading()).toBeUndefined()
  strip = EXPORT
  expect(await heading()).toBe(EXPORT.heading)
})

test('CT-03: the reply of the agent’s command is passed on as it is, and only trk leads to a new look', async ($, on) => {
  let looks = 0
  engine(on, () => (looks++, NOTHING))
  await $.session.start(START)
  await settled()
  const other = await $.tool.call({ tool: 'Bash', command: 'ls' })
  await settled()
  expect(looks).toBe(1)
  const ran = await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await settled()
  expect(looks).toBe(2)
  expect(ran).toEqual(other)
})

test('CT-04: without a usable answer there is no strip and the command ends as usual', async ($, on) => {
  engine(on, () => {
    throw new Error('cannot start trk')
  })
  await $.session.start(START)
  await settled()
  const ran = await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await settled()
  expect(ran.isError).toBeFalsy()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect(await ui.find({ type: 'Text', text: /trk/ })).toBeUndefined()
  await ui.unmount()
})

test('CT-04: with an older trk that refuses the options there is no strip either', async ($, on) => {
  engine(on, () => EXPORT, 2)
  await $.session.start(START)
  await settled()
  const ran = await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await settled()
  expect(ran.isError).toBeFalsy()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect(await ui.find({ type: 'Text', text: /trk/ })).toBeUndefined()
  await ui.unmount()
})

test('CT-06: after a look that was too slow, the end of the turn brings the strip back', async ($, on) => {
  let isSlow = false
  engine(on, () => {
    if (isSlow) throw new Error('two seconds are over')
    return EXPORT
  })
  await $.session.start(START)
  await settled()
  isSlow = true
  await $.tool.call({ tool: 'Bash', command: 'trk note 12 "half"' })
  await settled()
  isSlow = false
  await $.turn.complete({ answer: 'Done' } as any)
  await settled()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect((await ui.find({ type: 'Text', text: /^◼ PAY-12 Export$/ }))?.text).toBeDefined()
  await ui.unmount()
})

test('CT-06: the view a person has named is asked for', { options: { view: ' release ' } }, async ($, on) => {
  const calls: string[][] = []
  engine(on, argv => (calls.push(argv), EXPORT))
  await $.session.start(START)
  await settled()
  expect(calls).toEqual([['trk', 'strip', '--view', 'release']])
})

/** What the model reads beside a prompt of this kind. */
const beside = async ($: any, prompt: object) => {
  entered.length = 0
  await $.prompt.submit(prompt)
  return entered[0]?.context
}
const REQUEST = 'The heading should name the milestone too'

test('CT-08: a request of a person comes with one line about recording it and the issue in progress', { options: { remind: true } }, async ($, on) => {
  engine(on, () => EXPORT)
  await $.session.start(START)
  await settled()
  const context = await beside($, { text: REQUEST, origin: { kind: 'composer' } })
  expect(context).toHaveLength(1)
  expect(context[0]).toContain('trk new')
  expect(context[0]).toContain('PAY-12')
  // About 30 tokens for each message.
  expect(context[0].length).toBeLessThan(190)
})

for (const [what, prompt] of [
  ['a short answer', { text: 'yes, approved', origin: { kind: 'composer' } }],
  ['a command', { text: '/review the last three commits', command: { name: 'review', args: 'the last three commits' }, origin: { kind: 'composer' } }],
  ['a notification', { text: 'The background task has completed now', origin: { kind: 'task-notification' } }],
] as const) {
  test(`CT-08: ${what} gets no line`, { options: { remind: true } }, async ($, on) => {
    engine(on, () => EXPORT)
    await $.session.start(START)
    await settled()
    expect(await beside($, prompt)).toBeUndefined()
  })
}

test('CT-08: outside a project with trk nothing is added', { options: { remind: true } }, async ($, on) => {
  engine(on, () => NOTHING, 2)
  await $.session.start(START)
  await settled()
  expect(await beside($, { text: REQUEST, origin: { kind: 'composer' } })).toBeUndefined()
})

test('CT-08: nobody gets the line without asking for it', async ($, on) => {
  engine(on, () => EXPORT)
  await $.session.start(START)
  await settled()
  expect(await beside($, { text: REQUEST, origin: { kind: 'composer' } })).toBeUndefined()
})
