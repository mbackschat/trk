import { execFile } from "node:child_process"

/** Runs trk for a session and gives what it prints, or nothing without trk, outside a project, after an error or after two seconds. */
export const trk = (directory: string, session: string, ...args: string[]) =>
  new Promise<string | undefined>((resolve) => {
    const env = { ...process.env, TRK_SESSION: session }
    execFile("trk", args, { cwd: directory, env, timeout: 2000 }, (error, stdout) => resolve(error ? undefined : stdout))
  })
