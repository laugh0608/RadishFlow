import { Channel, invoke } from '@tauri-apps/api/core'
import { PROTOCOL_VERSION, receive } from './protocol.ts'
import type { Action, FeedDraftView, FeedEdit, FeedTarget, FieldKey, Frame, Reply, Request } from './protocol.ts'
import type { PasteEdit } from './feedPaste.ts'
import { startTrace } from './sampling.ts'
import { protectWork, versionBlock, versionIssue } from './versionHistory.ts'
import { nameIssue, reviewedCase } from './caseReview.ts'
import { allowsDelivery } from './caseDelivery.ts'

type Command = Exclude<Action, { command: 'attach_workbench' }>
type FeedQueue = { unitId: string, streamId: string, queue: { target: FeedTarget, edit: FeedEdit }[] }
type Typing = { field: FieldKey, text: string, enter?: boolean, feed?: FeedQueue }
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
let requestedList = false
let deadline: number | undefined
let trace: ReturnType<typeof startTrace>

export function observeCommit(frame: Frame | null, root: HTMLElement | null) {
  trace?.commit(frame, root)
}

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
  trace?.superseded(status.typing)
  trace?.disconnected()
  window.clearTimeout(deadline)
  publish({ frame: null, disconnected: true, error: String(error) })
}

function expectReceipt() {
  window.clearTimeout(deadline)
  deadline = window.setTimeout(() => fail('工作台未响应，请重新连接。'), 8000)
}

function dispatch(frame: Frame, action: Command, typing?: Typing, input?: number) {
  const request: Request = {
    protocolVersion: PROTOCOL_VERSION, requestId: String(++serial),
    sessionId: frame.sessionId, viewId: frame.viewId, action,
  }
  awaiting = request
  publish({ frame: recovery ? null : frame, pending: true, typing })
  expectReceipt()
  const args = { request }
  const sample = trace?.invoking(args, input)
  void invoke('workbench_command', args).then(sample?.ok, error => {
    sample?.error()
    // The subscription can acknowledge or replace this request before the
    // invoke promise settles. A late transport error has no newer authority.
    if (awaiting === request) fail(error)
    else console.warn('工作台旧请求的通信错误', request.requestId, error)
  })
}

export function send(action: Command) {
  const { frame } = status
  if (!frame || awaiting || !allowsDelivery(frame.snapshot, action)) return
  const { graph, controls, library, close } = frame.snapshot
  if (action.command === 'save_version' || action.command === 'continue_version') {
    const history = library?.history
    if (!history || versionBlock(frame.snapshot) || controls.saveId !== action.payload.saveId) return
    if (action.command === 'save_version') {
      if (versionIssue(history, action.payload.name, action.payload.note)) return
    } else {
      const { snapshotId, choice } = action.payload
      if (!history.versions.some(version => version.snapshotId === snapshotId)) return
      if (protectWork(frame.snapshot) ? choice !== 'keep' && choice !== 'discard' : choice !== 'continue') return
    }
  }
  if (action.command === 'close_case' && (!library || !graph || close)) return
  if (action.command === 'list_cases' || action.command === 'create_case' || action.command === 'open_case' ||
    action.command === 'preview_fork' || action.command === 'fork_case') {
    if (graph || !library || close || controls.phase !== 'idle') return
    if ((action.command === 'open_case' || action.command === 'preview_fork') && !reviewedCase(library, action.payload)) return
    if (action.command === 'fork_case') {
      const { fork } = library
      const { forkId, snapshotId, name } = action.payload
      if (!fork || !forkId || fork.forkId !== forkId || !reviewedCase(library, fork) ||
        !fork.history.versions.some(version => version.snapshotId === snapshotId) || nameIssue(name, library.entries)) return
    }
    if (action.command === 'list_cases') requestedList = true
  }
  if (action.command === 'open_saved_copy' && !frame.snapshot.controls.canOpenSaved) return
  if (action.command === 'cancel_run' && action.payload.runId !== frame.snapshot.controls.runId) return
  const input = action.command === 'undo' || action.command === 'cancel_run' || action.command === 'resume_auto'
    ? trace?.input(frame, action.command) : undefined
  dispatch(frame, action, undefined, input)
}

function sameTarget(a: FeedTarget, b: FeedTarget) {
  return a.kind === 'fraction' ? b.kind === 'fraction' && a.componentId === b.componentId : a.kind === b.kind
}

// A later field may already have focus while the previous one is awaiting
// Rust. Keep each pending value visible, including across unrelated replies.
export function pendingFeedText(state: Status, target: FeedTarget) {
  const queue = state.typing?.feed?.queue ?? []
  for (let i = queue.length - 1; i >= 0; --i) {
    const { target: other, edit } = queue[i]
    if (sameTarget(other, target)) return edit.kind === 'replace' ? edit.text : undefined
  }
}

function writeFeed(frame: Frame, feed: FeedQueue) {
  const { controls, library, drafts, close } = frame.snapshot
  const draft = drafts.find(d => d.feed?.unitId === feed.unitId && d.feed.streamId === feed.streamId)
  const item = feed.queue[0]
  if (!item || close || library?.delivery || !draft?.canEdit || !controls.canEdit) return false
  dispatch(frame, { command: 'edit_feed', payload: { draftId: draft.draftId, unitId: feed.unitId, ...item } },
    { field: 'feedTemperature', text: '', feed })
  return true
}

function enqueueFeed(target: FeedTarget, edit: FeedEdit) {
  const { frame, typing } = status
  if (!frame) return
  const draft = frame.snapshot.drafts.find(d => d.feed)
  if (!draft?.feed) return
  const { unitId, streamId } = draft.feed
  if (!awaiting) {
    writeFeed(frame, { unitId, streamId, queue: [{ target, edit }] })
    return
  }
  if (!typing?.feed || typing.feed.unitId !== unitId || typing.feed.streamId !== streamId) return
  // Index zero is in flight. Never overwrite it or move a keystroke across
  // an explicit restore or a unit switch.
  const queue = typing.feed.queue.slice()
  const last = queue.at(-1)
  if (queue.length > 1 && last?.edit.kind === 'replace' && edit.kind === 'replace' &&
      sameTarget(last.target, target)) queue.pop()
  queue.push({ target, edit })
  publish({ ...status, typing: { ...typing, feed: { unitId, streamId, queue } } })
}

export const editFeed = (target: FeedTarget, text: string) => enqueueFeed(target, { kind: 'replace', text })
export const restoreFeed = (target: FeedTarget) => enqueueFeed(target, { kind: 'restore' })
export const switchFeed = (target: FeedTarget, unit: string) => enqueueFeed(target, { kind: 'switch', unit })

// Never enqueue a table behind keystrokes or rebind it to a newer review.
export function pasteFeed(draftId: string, feed: FeedDraftView, edit: PasteEdit) {
  const frame = status.frame
  if (!frame || awaiting) return false
  const { controls, drafts, close, library } = frame.snapshot
  const draft = drafts.find(d => d.draftId === draftId && d.feed === feed)
  if (!draft?.canEdit || !controls.canEdit || close || library?.delivery) return false
  if (edit.kind === 'accept' || edit.kind === 'cancel') {
    if (feed.paste?.previewId !== edit.previewId) return false
    if (edit.kind === 'accept' && (!feed.paste.valid || !feed.paste.rows[edit.index])) return false
  }
  if (edit.kind === 'revert' && (!feed.canRevertPaste || feed.paste)) return false
  const { unitId, streamId } = feed
  dispatch(frame, { command: 'paste_feed', payload: { draftId, unitId, streamId, edit } })
  return true
}

function write(frame: Frame, typing: Typing) {
  if (frame.snapshot.library?.delivery) return false
  const { field, text } = typing
  const draft = frame.snapshot.drafts.find(d => d.field === field)
  if (!draft?.canEdit || !frame.snapshot.controls.canEdit) return false
  if (draft.text !== text) {
    dispatch(frame, { command: 'update_draft', payload: { field, draftId: draft.draftId, text } },
      typing, trace?.associated(typing))
    return true
  }
  if (typing.enter && field === 'heaterDuty' && draft.canDutyEnter && draft.submissionId) {
    dispatch(frame, {
      command: 'apply_draft', payload: { submissionId: draft.submissionId, intent: 'dutyEnter' },
    }, undefined, trace?.associated(typing))
    return true
  }
  return false
}

// Keep only the latest unacknowledged text. No queued command ever carries
// a draft or submission token from the previous review.
export function edit(field: FieldKey, text: string, enter = false) {
  if (!status.frame) return
  const typing = { field, text, enter }
  if (trace && enter && field === 'heaterDuty') {
    const queued = awaiting ? status.typing?.field === field
      : status.frame.snapshot.drafts.find(d => d.field === field)?.text !== text
    trace.enter(status.frame, typing, queued)
  }
  if (!awaiting) {
    if (!write(status.frame, typing)) trace?.superseded(typing)
  } else if (status.typing?.field === field && !status.typing.feed) {
    trace?.superseded(status.typing)
    publish({ ...status, typing })
  } else trace?.superseded(typing)
}

// A new composition supersedes Enter even before its first input event.
// Never replace the last confirmed text with an intermediate IME string.
export function cancelPendingEnter(field: FieldKey) {
  const { typing } = status
  if (typing?.field === field && typing.enter) {
    trace?.superseded(typing)
    publish({ ...status, typing: { ...typing, enter: false } })
  }
}

function incoming(reply: Reply) {
  trace?.reply('arrival', reply)
  if (status.disconnected) return trace?.reply('ignored', reply)
  const before = recovery ?? status.frame
  if (recovery && (reply.requestId !== awaiting?.requestId || reply.viewId !== recovery.viewId)) {
    return trace?.reply('ignored', reply)
  }
  // Out-of-scope requests are rejected without consuming a view sequence.
  // They carry no snapshot and must never become the new baseline.
  if (before && !recovery && reply.protocolVersion === PROTOCOL_VERSION &&
      reply.sequence === 0 && reply.data === null && reply.outcome === 'rejected' &&
      reply.diagnostic?.code === 'studio.workbench.stale' && reply.requestId) {
    if (reply.viewId !== before.viewId || reply.sessionId !== before.sessionId ||
        reply.requestId !== awaiting?.requestId) return trace?.reply('ignored', reply)
    trace?.reply('rejected', reply)
    trace?.superseded(status.typing)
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
      trace?.reply('recovery', reply)
      trace?.superseded(status.typing)
      recovery = before
      awaiting = null
      send({ command: 'get_snapshot' })
      return
    }
    trace?.reply('rejected', reply)
    fail(reply.diagnostic?.message ?? error)
    return
  }
  if (frame === before) return trace?.reply('ignored', reply)
  trace?.reply('adopted', reply, frame)
  const sent = awaiting
  let typing = status.typing
  if (!before || before.sessionId !== frame.sessionId || sent?.requestId === reply.requestId) {
    window.clearTimeout(deadline)
    awaiting = null
    recovery = null
    if (typing?.feed && sent?.action.command === 'edit_feed' && typing.feed.queue.length > 1) {
      const { feed } = typing
      if (reply.outcome === 'accepted' && sent.requestId === reply.requestId &&
          sent.sessionId === frame.sessionId && sent.viewId === frame.viewId &&
          writeFeed(frame, { ...feed, queue: feed.queue.slice(1) })) return
      publish({ frame, pending: false, error: (reply.diagnostic?.message ?? '进料编辑已过期') +
        '。后续输入未发送，请复核进料草稿。' })
      return
    }
    if (typing && sent?.action.command === 'update_draft' && reply.outcome === 'accepted' &&
        sent.sessionId === frame.sessionId && !frame.snapshot.close) {
      const draft = frame.snapshot.drafts.find(d => d.field === typing?.field)
      if (draft?.text === sent.action.payload.text && write(frame, typing)) return
    }
    trace?.superseded(typing)
    typing = undefined
  }
  const error = reply.diagnostic
    ? reply.diagnostic.message + ' · ' + reply.diagnostic.code
    : undefined
  publish({ frame, pending: !!awaiting, error, typing })
  const first = openOnArrival
  openOnArrival = false
  const { library, graph, controls, close } = frame.snapshot
  // Re-arm only after leaving the library or receiving its completed index.
  // An empty index still being loaded, including after a failure, must not loop.
  if (graph || close || (library?.loaded && controls.phase === 'idle')) requestedList = false
  if (graph || close || error || library?.delivery) return
  if (library) {
    if (!library.loaded && !requestedList && controls.phase === 'idle' && reply.outcome !== 'rejected') {
      send({ command: 'list_cases' })
    }
  } else if (first && controls.canOpen) {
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
      trace = startTrace(page, replies.id, () => !!awaiting || !status.frame)
      const args = { page, replies }
      const sample = trace?.invoking(args)
      void invoke('attach_workbench', args).then(sample?.ok, error => {
        sample?.error()
        fail(error)
      })
    } catch (error) {
      fail(error)
    }
  }
  // WKWebView's load notification can precede evaluation of the module.
  window.addEventListener('rf-ready', attach)
  attach()
}
