import { Plugin, usePlugin } from "@opencode/plugin/tui"
import { createEffect, createSignal, For, onCleanup, Show } from "solid-js"
import { trk } from "./trk.ts"

/** What `trk strip` prints. */
type Strip = {
  /** Null if there is nothing to show. */
  heading: string | null
  lines: { stage: "open" | "working" | "asked" | "review" | "finished"; text: string }[]
  more: string | null
}

function Issues(props: { sessionID: string }) {
  const context = usePlugin()
  const view = typeof context.options.view === "string" ? context.options.view.trim() : ""
  const [strip, draw] = createSignal<Strip>()
  let latest = 0
  const look = async (session: string) => {
    const turn = ++latest
    const directory = context.data.session.get(session)?.location.directory ?? (context.location ?? context.data.location.default())?.directory
    const printed = directory && (await trk(directory, session, "strip", "--view", view))
    // A slow answer must not replace a newer one.
    if (turn === latest) draw(printed ? JSON.parse(printed) : undefined)
  }
  createEffect(() => void look(props.sessionID))
  const stops = (["session.step.ended", "session.execution.succeeded"] as const).map((type) =>
    context.data.on(type, ({ data }) => void (data.sessionID === props.sessionID && look(data.sessionID))),
  )
  onCleanup(() => stops.forEach((stop) => stop()))
  const color = (stage: string) => (stage === "finished" || stage === "review" ? context.theme.text.muted : context.theme.text.base)
  return (
    <Show when={strip()?.heading}>
      <box flexDirection="column" paddingLeft={1}>
        <text fg={context.theme.text.muted} wrapMode="none">{strip()!.heading}</text>
        <For each={strip()!.lines}>{(line) => <text fg={color(line.stage)} wrapMode="none">{`  ${line.text}`}</text>}</For>
        <Show when={strip()!.more}>{(more) => <text fg={context.theme.text.muted}>{`  ${more()}`}</text>}</Show>
      </box>
    </Show>
  )
}

export default Plugin.define({
  id: "trk",
  setup(context) {
    return context.ui.slot({ append: "session.composer.top", render: (input) => <Issues sessionID={input.sessionID} /> })
  },
})
