import { atom, read, update } from 'claude-code'
import type { EngineInterface, ModelUsage, Register } from 'claude-code'

import type { Strip } from '../types'

const NOTHING: Strip = { heading: null, lines: [], more: null, working: [] }
const shown = atom({ plugin: 'trk-issues', key: 'strip' } as const, NOTHING)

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

/** What `trk` has put together, so that every agent shows the same. It reads only the copy in this clone. */
async function refresh($: EngineInterface, view: string) {
  const turn = ++latest
  let strip = NOTHING
  try {
    // The same variable by which trk knows the session in the agent's own commands.
    const env = { CLAUDE_CODE_SESSION_ID: await $.session.id() }
    const { exitCode, stdout } = await $.process.run(['trk', 'strip', '--view', view], { env, timeoutMs: 2000 })
    if (exitCode !== 0) throw new Error('trk refused')
    strip = JSON.parse(stdout) as Strip
    isProject = true
  } catch {
    // Without trk, with an older one, outside a project or after two seconds there is no strip. Where one look has worked, the end of the
    // turn looks again, because a busy computer is a reason too.
  }
  // A slow answer must not replace a newer one.
  if (turn === latest) await update($, shown, () => strip)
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
    const { working } = await read($, shown)
    const now = working.length ? ` You work on ${working.slice(0, 5).join(', ')}.` : ''
    const line = `If this asks for work, record it in trk before you start: trk new, or a point of an open issue. Not for a question or a tiny edit.${now}`
    return next({ ...e, context: [...(e.context ?? []), line] })
  })

  on('ui.render', { component: 'AbovePrompt' }, async ($, e, next) => {
    const { heading, lines, more } = await read($, shown)
    if (e.props.hasSurvey || !heading) return next(e)

    const { Box, Text } = $.ui.resolve(e)
    return (
      <Box flexDirection="column">
        <Text wrap="truncate-end" dimColor>{heading}</Text>
        <Box flexDirection="column" paddingLeft={2}>
          {lines.map(({ stage, text }) => (
            <Text wrap="truncate-end" bold={stage === 'asked'} dimColor={stage === 'finished' || stage === 'review'}>
              {text}
            </Text>
          ))}
          {more ? <Text dimColor>{more}</Text> : null}
        </Box>
      </Box>
    )
  })
}
