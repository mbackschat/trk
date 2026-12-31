import { expect, test } from 'claude-code/testing'

const BAND = {
  plugin: 'trk-issues',
  component: 'AbovePrompt',
  props: { hasSurvey: false, isCollapsed: false, isWorking: false, maxRows: 20, bodyColumns: 100, scroll: { offset: 0, bodyRows: 20 }, view: {} },
} as const

const row = (number: number, stage: string, title: string, blocked_by: number[] = [], milestone_progress: unknown = null) => ({
  name: `PAY-${number}`,
  number,
  title,
  stage,
  blocked_by,
  milestone_progress,
})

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
    if (e.argv[1] !== 'spent') return { value: { exitCode: 0, stderr: '', stdout: '[]' } }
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
  expect(calls).toEqual(['ls'])
})

const START = { cwd: '/', surface: 'terminal', isInteractive: true } as const

test('CT-01: the strip orders the issues, says what waits, and shortens the list', async ($, on) => {
  const calls: string[][] = []
  engine(on, argv => {
    calls.push(argv)
    return [row(3, 'finished', 'Currency'), row(12, 'working', 'Export'), row(14, 'open', 'Refund', [12, 3]), row(8, 'asked', 'Rounding'), row(20, 'open', 'Letter'), row(21, 'open', 'Mail')]
  })
  await $.session.start(START)
  await settled()
  for (const surface of ['terminal', 'desktop'] as const) {
    const ui = await $.ui.mount({ ...BAND, surface })
    for (const text of [/^trk · PAY-8 waits for you · 1 of 6 done · 1 in progress$/, /^! PAY-8 Rounding$/, /^◼ PAY-12 Export$/, /^◻ PAY-14 Refund › waits for PAY-12$/, /^… \+1 done$/]) {
      expect((await ui.find({ type: 'Text', text }))?.text).toBeDefined()
    }
    expect(await ui.find({ type: 'Text', text: /PAY-3 / })).toBeUndefined()
    await ui.unmount()
  }
  // CT-02: every look is offline.
  expect(calls.every(argv => argv.includes('--offline') && argv.includes('--session'))).toBe(true)
})

test('CT-01: the strip goes away once everything is finished and comes back with the next issue', async ($, on) => {
  let issues = [row(3, 'finished', 'Currency'), row(12, 'finished', 'Export')]
  engine(on, () => issues)
  await $.session.start(START)
  await settled()
  const before = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect(await before.find({ type: 'Text', text: /trk|PAY/ })).toBeUndefined()
  await before.unmount()
  issues = [...issues, row(14, 'working', 'Refund')]
  await $.tool.call({ tool: 'Bash', command: 'trk next' })
  await settled()
  const after = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect((await after.find({ type: 'Text', text: /^trk · 2 of 3 done · 1 in progress$/ }))?.text).toBeDefined()
  await after.unmount()
})

test('CT-03: the reply of the agent’s command is passed on as it is, and only trk leads to a new look', async ($, on) => {
  let looks = 0
  engine(on, () => (looks++, []))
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
  engine(on, () => [row(1, 'working', 'Never shown')], 2)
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
    return [row(12, 'working', 'Export')]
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

test('CT-06: a view that cannot be read does not hide the issues of the session', { options: { view: 'mistyped' } }, async ($, on) => {
  engine(on, argv => {
    if (argv.includes('--view')) throw new Error('no such view')
    return [row(12, 'working', 'Export')]
  })
  await $.session.start(START)
  await settled()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect((await ui.find({ type: 'Text', text: /^◼ PAY-12 Export$/ }))?.text).toBeDefined()
  await ui.unmount()
})

test('CT-01: what does not fit is counted by its stage', async ($, on) => {
  const many = (from: number, count: number, stage: string) => Array.from({ length: count }, (_, i) => row(from + i, stage, 'Work'))
  engine(on, () => [...many(1, 3, 'finished'), ...many(10, 6, 'working'), ...many(20, 4, 'open')])
  await $.session.start(START)
  await settled()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  expect((await ui.find({ type: 'Text', text: /^… \+8 issues \(1 in progress, 4 open, 3 done\)$/ }))?.text).toBeDefined()
  await ui.unmount()
})

test('CT-09: the heading begins with what waits for the person and fits 80 columns', async ($, on) => {
  const milestone = { name: 'M2', title: 'Tax', done: 3, issues: 8 }
  engine(on, () => [...[8, 9, 253].map(number => row(number, 'asked', 'Upload')), row(12, 'working', 'Export', [], milestone), row(3, 'finished', 'Currency')])
  await $.session.start(START)
  await settled()
  const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
  const heading = (await ui.find({ type: 'Text', text: /^trk · / }))?.text
  await ui.unmount()
  expect(heading).toBe('trk · PAY-8 and 2 more wait for you · 1 of 5 done · 1 in progress · M2 3/8 Tax')
  expect(heading!.length).toBeLessThan(81)
})

test('CT-07: the heading ends with the milestone of the unfinished issues and its progress', async ($, on) => {
  const tax = { name: 'M2', title: 'Tax office', done: 3, issues: 8 }
  const old = { name: 'M1', title: 'Receipts', done: 5, issues: 5 }
  let issues = [row(1, 'finished', 'Currency', [], old), row(2, 'working', 'Export', [], tax), row(3, 'open', 'Print', [], tax)]
  engine(on, () => issues)
  const heading = async () => {
    await $.tool.call({ tool: 'Bash', command: 'trk ls' })
    await settled()
    const ui = await $.ui.mount({ ...BAND, surface: 'terminal' })
    const text = (await ui.find({ type: 'Text', text: /^trk · / }))?.text
    await ui.unmount()
    return text
  }
  await $.session.start(START)
  expect(await heading()).toBe('trk · 1 of 3 done · 1 in progress · M2 3/8 Tax office')
  // With several there is no room for titles.
  issues = [...issues, row(4, 'open', 'Letter', [], { ...tax, name: 'M3', done: 0 }), row(5, 'open', 'Loose')]
  expect(await heading()).toBe('trk · 1 of 5 done · 1 in progress · M2 3/8, M3 0/8')
})

/** What the model reads beside a prompt of this kind. */
const beside = async ($: any, prompt: object) => {
  entered.length = 0
  await $.prompt.submit(prompt)
  return entered[0]?.context
}
const REQUEST = 'The heading should name the milestone too'

test('CT-08: a request of a person comes with one line about recording it and the issue in progress', { options: { remind: true } }, async ($, on) => {
  engine(on, () => [row(3, 'finished', 'Currency'), row(12, 'working', 'Export')])
  await $.session.start(START)
  await settled()
  const context = await beside($, { text: REQUEST, origin: { kind: 'composer' } })
  expect(context).toHaveLength(1)
  expect(context[0]).toContain('trk new')
  expect(context[0]).toContain('PAY-12')
  expect(context[0]).not.toContain('PAY-3')
  // About 30 tokens for each message.
  expect(context[0].length).toBeLessThan(190)
})

for (const [what, prompt] of [
  ['a short answer', { text: 'yes, approved', origin: { kind: 'composer' } }],
  ['a command', { text: '/review the last three commits', command: { name: 'review', args: 'the last three commits' }, origin: { kind: 'composer' } }],
  ['a notification', { text: 'The background task has completed now', origin: { kind: 'task-notification' } }],
] as const) {
  test(`CT-08: ${what} gets no line`, { options: { remind: true } }, async ($, on) => {
    engine(on, () => [row(12, 'working', 'Export')])
    await $.session.start(START)
    await settled()
    expect(await beside($, prompt)).toBeUndefined()
  })
}

test('CT-08: outside a project with trk nothing is added', { options: { remind: true } }, async ($, on) => {
  engine(on, () => [], 2)
  await $.session.start(START)
  await settled()
  expect(await beside($, { text: REQUEST, origin: { kind: 'composer' } })).toBeUndefined()
})

test('CT-08: nobody gets the line without asking for it', async ($, on) => {
  engine(on, () => [row(12, 'working', 'Export')])
  await $.session.start(START)
  await settled()
  expect(await beside($, { text: REQUEST, origin: { kind: 'composer' } })).toBeUndefined()
})
