import { atom, read, update } from 'claude-code'
import type { EngineInterface, ModelUsage, Register } from 'claude-code'

import type { Issue } from '../types'

const shown = atom({ plugin: 'trk-issues', key: 'issues' } as const, [])

const SIGNS = { asked: '!', working: '◼', open: '◻', finished: '✔' } as const
const NAMES = { asked: 'waiting for you', working: 'in progress', open: 'open', finished: 'done' } as const
const ORDER = Object.keys(SIGNS) as Issue['stage'][]
const MOST = 5
/** Where the words of a person come from: the terminal, another device, a program that asks for them. */
const PEOPLE = ['composer', 'bridge', 'sdk']
/** Shorter ones are answers, such as "yes, approved". */
const WORDS = 4

let latest = 0
let isProject = false
/** New input, cached input and output of the session since the last report. */
let used = [0, 0, 0]
let reports: Promise<unknown> = Promise.resolve()

const add = (usage?: ModelUsage | null) => {
  if (!usage) return
  // What is written to the cache was read for the first time, so it is new input.
  const now = [usage.input_tokens + usage.cache_creation_input_tokens, usage.cache_read_input_tokens, usage.output_tokens]
  used = used.map((count, index) => count + now[index]!)
}

/** Tells trk on this computer what the session has used. The handover takes it along, so that it needs no push of its own. */
function report($: EngineInterface) {
  reports = reports.then(async () => {
    const now = used
    if (now.every(count => count === 0)) return
    used = [0, 0, 0]
    const ran = await $.process
      .run(['trk', 'spent', '--input', `${now[0]}`, '--cached', `${now[1]}`, '--output', `${now[2]}`], { env: { CLAUDE_CODE_SESSION_ID: await $.session.id() }, timeoutMs: 2000 })
      .catch(() => undefined)
    // An older trk or a busy computer: they come with the next report.
    if (ran?.exitCode !== 0) used = used.map((count, index) => count + now[index]!)
  })
  return reports
}

/** Only the copy in this clone is read, so that no look becomes a request to the server. */
async function list($: EngineInterface, words: string[]): Promise<Issue[]> {
  const argv = ['trk', 'ls', ...words, '--offline', '--limit', '200', '--json', 'name,number,title,stage,blocked_by,milestone_progress']
  // The same variable by which trk knows the session in the agent's own commands.
  const env = { CLAUDE_CODE_SESSION_ID: await $.session.id() }
  const { exitCode, stdout } = await $.process.run(argv, { env, timeoutMs: 2000 })
  if (exitCode !== 0) throw new Error('trk refused')
  return JSON.parse(stdout) as Issue[]
}

async function refresh($: EngineInterface, view: string) {
  const turn = ++latest
  let issues: Issue[] = []
  try {
    issues = await list($, ['--session'])
    isProject = true
    if (view) {
      const own = new Set(issues.map(issue => issue.number))
      // A mistyped view must not hide what the session works on.
      const others = await list($, ['--view', view]).catch(() => [])
      issues = [...issues, ...others.filter(issue => !own.has(issue.number))]
    }
  } catch {
    // Without trk, with an older one, outside a project or after two seconds there is no strip. Where one look has worked, the end of the
    // turn looks again, because a busy computer is a reason too.
    issues = []
  }
  // A slow answer must not replace a newer one.
  if (turn === latest) await update($, shown, () => issues)
}

export const register: Register = (on, options) => {
  const view = typeof options.view === 'string' ? options.view.trim() : ''

  on('session.start', async ($, e, next) => {
    const started = await next(e)
    void refresh($, view)
    return started
  })

  if (options.tokens !== false) {
    // Also the requests of subagents, which work for the same session.
    on('turn.step', async function* ($, e, next) {
      const step = yield* next(e)
      add(step.usage)
      return step
    })

    on('session.compact', async ($, e, next) => {
      const compacted = await next(e)
      if ('usage' in compacted) add(compacted.usage)
      return compacted
    })
  }

  on('tool.call', { tool: 'Bash' }, async ($, e, next) => {
    const isTrk = /\btrk\b/.test(e.command)
    // Before the command: a claim begins with it and a handover ends with it.
    if (isTrk) await report($)
    const ran = await next(e)
    if (isTrk) void refresh($, view)
    return ran
  })

  on('turn.complete', async ($, e, next) => {
    if (isProject) {
      void report($)
      void refresh($, view)
    }
    return next(e)
  })

  // Rules at the beginning of a long conversation fade. On 2026-12-31 an agent worked on six requests of a person without recording one, although
  // its instructions said so. This line stands beside the request itself, also of one that is typed while the agent works. Nobody sees it and
  // its benefit is not proven, so it is for those who ask for it.
  on('prompt.submit', async ($, e, next) => {
    const isRequest = PEOPLE.includes(e.origin.kind) && !e.command && !e.isMeta && e.text.trim().split(/\s+/).length >= WORDS
    if (options.remind !== true || !isProject || !isRequest) return next(e)
    const working = (await read($, shown)).filter(issue => issue.stage === 'working').map(issue => issue.name)
    const now = working.length ? ` You work on ${working.slice(0, MOST).join(', ')}.` : ''
    const line = `If this asks for work, record it in trk before you start: trk new, or a point of an open issue. Not for a question or a tiny edit.${now}`
    return next({ ...e, context: [...(e.context ?? []), line] })
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const issues = await read($, shown)
    // A list of finished work only would stay for the rest of the session and look like something to do.
    if (e.props.hasSurvey || issues.every(issue => issue.stage === 'finished')) return next(e)

    const { Box, Text } = $.ui.resolve(e)
    const count = (stage: Issue['stage'], among = issues) => among.filter(issue => issue.stage === stage).length
    const sorted = [...issues].sort((a, b) => ORDER.indexOf(a.stage) - ORDER.indexOf(b.stage) || a.number - b.number)
    const parts = [`${count('finished')} of ${issues.length} done`]
    if (count('working')) parts.push(`${count('working')} ${NAMES.working}`)
    // A bare number made a person ask what it was (2026-12-31). It can be a question or a step that only a person can do.
    const [first, ...others] = sorted.filter(issue => issue.stage === 'asked')
    if (first) parts.unshift(`${first.name} ${others.length ? `and ${others.length} more wait` : 'waits'} for you`)

    // Finished issues of an earlier milestone would only distract from the one that is worked on.
    const milestones = new Map(issues.flatMap(({ stage, milestone_progress: m }) => (m && stage !== 'finished' ? [[m.name, m] as const] : [])))
    if (milestones.size) {
      parts.push([...milestones.values()].map(m => `${m.name} ${m.done}/${m.issues}${milestones.size === 1 ? ` ${m.title}` : ''}`).join(', '))
    }

    const unfinished = new Map(issues.filter(issue => issue.stage !== 'finished').map(issue => [issue.number, issue.name]))
    const rest = sorted.slice(MOST)
    const kinds = ORDER.filter(stage => count(stage, rest)).map(stage => `${count(stage, rest)} ${NAMES[stage]}`)
    const more = kinds.length > 1 ? `${rest.length} issues (${kinds.join(', ')})` : kinds[0]
    const lines = sorted.slice(0, MOST).map(issue => {
      const waits = issue.stage === 'open' ? issue.blocked_by.flatMap(number => unfinished.get(number) ?? []) : []
      const text = `${SIGNS[issue.stage]} ${issue.name} ${issue.title}${waits.length ? ` › waits for ${waits.join(', ')}` : ''}`
      return (
        <Text wrap="truncate-end" bold={issue.stage === 'asked'} dimColor={issue.stage === 'finished'}>
          {text}
        </Text>
      )
    })

    return (
      <Box flexDirection="column">
        <Text wrap="truncate-end" dimColor>{`trk · ${parts.join(' · ')}`}</Text>
        <Box flexDirection="column" paddingLeft={2}>
          {lines}
          {more ? <Text dimColor>{`… +${more}`}</Text> : null}
        </Box>
      </Box>
    )
  })
}
