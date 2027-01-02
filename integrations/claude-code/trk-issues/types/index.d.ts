/** What `trk strip` prints. */
export type Strip = {
  /** Null if there is nothing to show. */
  heading: string | null
  lines: { stage: 'open' | 'working' | 'asked' | 'review' | 'finished'; text: string }[]
  more: string | null
  /** The names of the issues in progress. */
  working: string[]
}

declare module 'claude-code' {
  interface PluginState {
    'trk-issues': { strip: Strip }
  }
}
