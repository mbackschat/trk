export type Issue = {
  name: string
  number: number
  title: string
  stage: 'open' | 'working' | 'asked' | 'finished'
  blocked_by: number[]
  milestone_progress: { name: string; title: string; done: number; issues: number } | null
}

declare module 'claude-code' {
  interface PluginState {
    'trk-issues': { issues: Issue[] }
  }
}
