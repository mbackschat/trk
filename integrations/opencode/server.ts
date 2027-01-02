import { Plugin } from "@opencode/plugin"
import { trk } from "./trk.ts"

const TYPES = ["session.step.ended", "session.step.failed", "session.compaction.ended", "session.compaction.failed"] as const

/** Counts what each issue costs. It runs beside the session, so the model sees nothing of it. */
export default Plugin.define({
  id: "trk",
  async setup(ctx) {
    if (ctx.options.tokens === false) return
    const directory = ctx.location.directory
    /** New input, cached input and output of a session that trk could not take, for the next report. */
    const left = new Map<string, number[]>()
    /** Subagents that have claimed an issue themselves. All others work for the session that has started them. */
    const claiming = new Set<string>()
    let reports: Promise<unknown> = Promise.resolve()

    const payer = async (id: string): Promise<string> => {
      for (let at = id; ; ) {
        if (claiming.has(at)) return at
        const parent = (await ctx.session.get({ sessionID: at }).catch(() => undefined))?.parentID
        if (!parent) return at
        at = parent
      }
    }
    const report = async (session: string, tokens: number[]) => {
      const sum = tokens.map((count, index) => count + (left.get(session)?.[index] ?? 0))
      const args = ["spent", "--input", `${sum[0]}`, "--cached", `${sum[1]}`, "--output", `${sum[2]}`]
      if ((await trk(directory, session, ...args)) === undefined) left.set(session, sum)
      else left.delete(session)
    }
    /** One after another, in the order of the session. */
    const then = (run: () => Promise<unknown>) => (reports = reports.then(run).catch(() => undefined))

    const stop = new AbortController()
    const listen = async () => {
      for await (const { data } of ctx.event.subscribe({ signal: stop.signal, types: [...TYPES] })) {
        const { sessionID, tokens } = data
        if (!tokens) continue
        // What is written to the cache was read for the first time, so it is new input.
        const used = [tokens.input + tokens.cache.write, tokens.cache.read, tokens.output + tokens.reasoning]
        then(async () => report(await payer(sessionID), used))
      }
    }
    void listen().catch(() => undefined)

    const isTrk = (event: { tool: string; input: unknown }) => event.tool === "shell" && /\btrk\b/.test((event.input as { command?: string })?.command ?? "")
    await ctx.tool.hook("execute.before", async (event) => {
      if (!isTrk(event)) return
      // Before the command: a claim begins with it and a handover ends with it. An empty report says that the session is counted from here on.
      await then(() => report(event.sessionID, [0, 0, 0]))
    })
    await ctx.tool.hook("execute.after", async (event) => {
      if (!isTrk(event) || claiming.has(event.sessionID)) return
      const claimed = await trk(directory, event.sessionID, "ls", "--session", "--offline", "--json", "number")
      if (claimed && JSON.parse(claimed).length) claiming.add(event.sessionID)
    })
    return () => stop.abort()
  },
})
