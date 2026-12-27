import { Channel, invoke } from '@tauri-apps/api/core'
import { PROTOCOL_VERSION, receive } from './protocol.ts'
import type { Action, FieldKey, Frame, Reply, Request } from './protocol.ts'

type Command = Exclude<Action, { command: 'attach_workbench' }>
type Typing = { field: FieldKey, text: string, enter?: boolean }
type Status = {
  frame: Frame | null
  error?: string
  pending?: boolean
  disconnected?: boolean
  typing?: Typing
}

let status: Status = { frame: null }
const listeners = new Set<() => void>()
let serial = 1
let awaiting: Request | null = null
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

function dispatch(frame: Frame, action: Command, typing?: Typing) {
  const request: Request = {
    protocolVersion: PROTOCOL_VERSION, requestId: String(++serial),
    sessionId: frame.sessionId, viewId: frame.viewId, action,
  }
  awaiting = request
  publish({ frame: recovery ? null : frame, pending: true, typing })
  expectReceipt()
  void invoke('workbench_command', { request }).catch(error => {
    // The subscription can acknowledge or replace this request before the
    // invoke promise settles. A late transport error has no newer authority.
    if (awaiting === request) fail(error)
    else console.warn('工作台旧请求的通信错误', request.requestId, error)
  })
}

export function send(action: Command) {
  const { frame } = status
  if (!frame || awaiting) return
  if (action.command === 'cancel_run' && action.payload.runId !== frame.snapshot.controls.runId) return
  dispatch(frame, action)
}

function write(frame: Frame, typing: Typing) {
  const { field, text } = typing
  const draft = frame.snapshot.drafts.find(d => d.field === field)
  if (!draft?.canEdit || !frame.snapshot.controls.canEdit) return false
  if (draft.text !== text) {
    dispatch(frame, { command: 'update_draft', payload: { field, draftId: draft.draftId, text } }, typing)
    return true
  }
  if (typing.enter && field === 'heaterDuty' && draft.canDutyEnter && draft.submissionId) {
    dispatch(frame, {
      command: 'apply_draft', payload: { submissionId: draft.submissionId, intent: 'dutyEnter' },
    })
    return true
  }
  return false
}

// Keep only the latest unacknowledged text. No queued command ever carries
// a draft or submission token from the previous review.
export function edit(field: FieldKey, text: string, enter = false) {
  if (!status.frame) return
  const typing = { field, text, enter }
  if (!awaiting) write(status.frame, typing)
  else if (status.typing?.field === field) publish({ ...status, typing })
}

// A new composition supersedes Enter even before its first input event.
// Never replace the last confirmed text with an intermediate IME string.
export function cancelPendingEnter(field: FieldKey) {
  const { typing } = status
  if (typing?.field === field && typing.enter) publish({ ...status, typing: { ...typing, enter: false } })
}

function incoming(reply: Reply) {
  if (status.disconnected) return
  const before = recovery ?? status.frame
  if (recovery && (reply.requestId !== awaiting?.requestId || reply.viewId !== recovery.viewId)) return
  // Out-of-scope requests are rejected without consuming a view sequence.
  // They carry no snapshot and must never become the new baseline.
  if (before && !recovery && reply.protocolVersion === PROTOCOL_VERSION &&
      reply.sequence === 0 && reply.data === null && reply.outcome === 'rejected' &&
      reply.diagnostic?.code === 'studio.workbench.stale' && reply.requestId) {
    if (reply.viewId !== before.viewId || reply.sessionId !== before.sessionId ||
        reply.requestId !== awaiting?.requestId) return
    window.clearTimeout(deadline)
    awaiting = null
    publish({ frame: before, pending: false, error: '操作已过期，请核对当前状态。 · ' + reply.diagnostic.code })
    return
  }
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
  const sent = awaiting
  let typing = status.typing
  if (!before || before.sessionId !== frame.sessionId || sent?.requestId === reply.requestId) {
    window.clearTimeout(deadline)
    awaiting = null
    recovery = null
    if (typing && sent?.action.command === 'update_draft' && reply.outcome === 'accepted' &&
        sent.sessionId === frame.sessionId && !frame.snapshot.close) {
      const draft = frame.snapshot.drafts.find(d => d.field === typing?.field)
      if (draft?.text === sent.action.payload.text && write(frame, typing)) return
    }
    typing = undefined
  }
  const error = reply.diagnostic
    ? reply.diagnostic.message + ' · ' + reply.diagnostic.code
    : undefined
  publish({ frame, pending: !!awaiting, error, typing })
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
