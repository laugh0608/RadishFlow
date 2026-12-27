import { Channel, invoke } from '@tauri-apps/api/core'
import { PROTOCOL_VERSION, receive } from './protocol.ts'
import type { Action, Frame, Reply, Request } from './protocol.ts'

type Command = Exclude<Action, { command: 'attach_workbench' }>
type Status = { frame: Frame | null, error?: string, pending?: boolean, disconnected?: boolean }

let status: Status = { frame: null }
const listeners = new Set<() => void>()
let serial = 1
let awaiting: string | null = null
let recovery: Frame | null = null
let openOnArrival = true
let deadline: number | undefined

export function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
export const current = () => status

function publish(next: Status) {
  status = next
  listeners.forEach(listener => listener())
}

function fail(error: unknown) {
  window.clearTimeout(deadline)
  publish({ frame: null, disconnected: true, error: String(error) })
}

function expectReceipt() {
  window.clearTimeout(deadline)
  deadline = window.setTimeout(() => fail('工作台未响应，请重新连接。'), 8000)
}

export function send(action: Command) {
  const frame = status.frame
  if (!frame || awaiting) return
  const request: Request = {
    protocolVersion: PROTOCOL_VERSION, requestId: String(++serial),
    sessionId: frame.sessionId, viewId: frame.viewId, action,
  }
  awaiting = request.requestId
  publish({ frame: recovery ? null : frame, pending: true })
  expectReceipt()
  void invoke('workbench_command', { request }).catch(fail)
}

function incoming(reply: Reply) {
  if (status.disconnected) return
  const before = recovery ?? status.frame
  if (recovery && (reply.requestId !== awaiting || reply.viewId !== recovery.viewId)) return
  let frame: Frame
  try {
    if (recovery && reply.data?.kind !== 'snapshot') throw Error('无法恢复工作台快照。')
    frame = receive(before, reply)
  } catch (error) {
    if (before && !recovery && reply.sequence > 0 && reply.protocolVersion === PROTOCOL_VERSION) {
      recovery = before
      awaiting = null
      send({ command: 'get_snapshot' })
      return
    }
    fail(reply.diagnostic?.message ?? error)
    return
  }
  if (frame === before) return
  if (!before || awaiting === reply.requestId) {
    window.clearTimeout(deadline)
    awaiting = null
    recovery = null
  }
  const error = reply.diagnostic
    ? reply.diagnostic.message + ' · ' + reply.diagnostic.code
    : undefined
  publish({ frame, pending: !!awaiting, error })
  const first = openOnArrival
  openOnArrival = false
  if (first && frame.snapshot.controls.canOpen && !frame.snapshot.graph && !error) {
    send({ command: 'open_sample_copy' })
  }
}

export function connect() {
  expectReceipt()
  const attach = () => {
    const page = (window as Window & { __RF_PAGE__?: string }).__RF_PAGE__
    if (!page) return
    window.removeEventListener('rf-ready', attach)
    try {
      const replies = new Channel<Reply>(incoming)
      void invoke('attach_workbench', { page, replies }).catch(fail)
    } catch (error) {
      fail(error)
    }
  }
  // WKWebView's load notification can precede evaluation of the module.
  window.addEventListener('rf-ready', attach)
  attach()
}
