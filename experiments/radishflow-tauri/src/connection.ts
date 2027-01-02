import { Channel, invoke } from '@tauri-apps/api/core'
import { PROTOCOL_VERSION, receive } from './protocol.ts'
import type { Action, DraftView, FeedDraftView, FeedEdit, FeedTarget, Frame, GraphView, Reply, Request } from './protocol.ts'
import {
  allowsEquipment, equipmentRequest, sameEquipment, type EquipmentEdit, type EquipmentMode, type EquipmentTarget,
} from './equipmentProtocol.ts'
import type { PasteEdit } from './feedPaste.ts'
import { startTrace } from './sampling.ts'
import { allowsModelHistory } from './modelHistory.ts'
import { protectWork, versionBlock, versionIssue } from './versionHistory.ts'
import { nameIssue, reviewedCase, reviewedVersionSource } from './caseReview.ts'
import { allowsBasis, basisLocked } from './basisProtocol.ts'
import { allowsDelivery } from './caseDelivery.ts'
import { allowsCanvas, canvasQueue } from './canvasQueue.ts'
import { allowsTopology } from './topologyProtocol.ts'
import { allowsVapor } from './vaporDesign.ts'
import { allowsHeater } from './heaterDesign.ts'

type Command = Exclude<Action, { command: 'attach_workbench' }>
type Edits<T> = { target: T, edit: FeedEdit }[]
type FeedQueue = Edits<FeedTarget>
type Typing = Pick<DraftView, 'unitId' | 'field'> & {
  streamId?: string
  text: string
  enter?: boolean
  feed?: FeedQueue
  equipment?: Edits<EquipmentTarget>
}
type Status = {
  frame: Frame | null
  error?: string
  pending?: boolean
  disconnected?: boolean
  queuedView?: boolean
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
const canvas = canvasQueue(() => {
  if (status.frame && !awaiting && !recovery) flushCanvas(status.frame)
})

function flushCanvas(frame: Frame) {
  const action = canvas.next(frame)
  if (!action) return false
  dispatch(frame, action)
  return true
}

export function observeCommit(frame: Frame | null, root: HTMLElement | null) {
  trace?.commit(frame, root)
}

export function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
export const current = () => status

function publish(next: Status) {
  status = { ...next, queuedView: canvas.pending() }
  listeners.forEach(listener => listener())
}

function fail(error: unknown) {
  trace?.superseded(status.typing)
  trace?.disconnected()
  canvas.clear()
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

export const beginCanvasDrag = canvas.beginDrag

// Opening the picker just after scrolling may race the coalesced camera
// receipt. Only that exact receipt may keep an uncommitted world point.
let layoutReceipt: { frame: Frame, placeId?: string | null, editId?: string | null } | undefined
export function retainsPreview(placeId: string | null) {
  return !!placeId && !!layoutReceipt && layoutReceipt.frame === status.frame && layoutReceipt.placeId === placeId
}

// A port choice is still local before requesting a preview. A plain move
// also preserves the named ports, but never transfers a preview credential.
export function retainsTopologyChoice(editId: string | null) {
  return !!editId && !!layoutReceipt && layoutReceipt.frame === status.frame && layoutReceipt.editId === editId
}

export function requestSave() {
  const { frame } = status
  if (!frame || recovery || frame.snapshot.close) return
  if (canvas.finish(frame, awaiting, 'save_copy')) return
  const { saveId, dirty, layout } = frame.snapshot.controls
  if (saveId && (dirty || layout?.dirty)) send({ command: 'save_copy', payload: { saveId } })
}

export function send(action: Command): boolean {
  const { frame } = status
  if (!frame || !allowsDelivery(frame.snapshot, action) ||
      !allowsBasis(frame.snapshot, action, canvas.busy()) || !allowsTopology(frame.snapshot, action, canvas.busy())) return false
  if (action.command === 'place_unit' || action.command === 'move_unit' || action.command === 'set_viewport') {
    if (recovery || !allowsCanvas(frame, action)) return false
    if (action.command === 'set_viewport') {
      if (awaiting && !['place_unit', 'move_unit', 'set_viewport'].includes(awaiting.action.command)) return false
      if (!canvas.viewport(frame, action.payload.viewport)) return false
      if (!status.queuedView) publish(status)
      return true
    }
  }
  if (action.command === 'close_case' && canvas.finish(frame, awaiting, 'close_case')) return true
  if (awaiting) return false
  return sendReady(frame, action) ?? false
}

function sendReady(frame: Frame, action: Command) {
  const { graph, controls, library, close } = frame.snapshot
  if (controls.vaporDesign && !['vapor_design', 'cancel_run', 'get_snapshot'].includes(action.command)) return
  if (action.command === 'vapor_design' && (canvas.busy() || !allowsVapor(frame.snapshot, action.payload))) return
  if (controls.heaterDesign && !['heater_design', 'cancel_run', 'get_snapshot'].includes(action.command)) return
  if (action.command === 'heater_design' && (canvas.busy() || !allowsHeater(frame.snapshot, action.payload))) return
  if (library?.active?.authoring) {
    switch (action.command) {
      case 'pause_auto':
        if (close || !controls.canPause || Object.keys(action).length !== 1) return
        break
      case 'resume_auto':
        if (close || !controls.canResume || Object.keys(action).length !== 1) return
        break
      case 'cancel_run':
        if (close || !controls.runId || Object.keys(action).length !== 2 ||
            !action.payload || Object.keys(action.payload).length !== 1) return
        break
      case 'open_sample_copy': case 'open_saved_copy': case 'save_version': case 'continue_version': return
      case 'save_copy':
        if (close || !(controls.dirty || controls.layout?.dirty) ||
            !controls.saveId || controls.saveId !== action.payload.saveId) return
        if (canvas.finish(frame, awaiting, 'save_copy')) return true
        break
    }
  }
  if (action.command === 'resolve_close' && canvas.pending()) {
    if (!close || close.closeId !== action.payload.closeId || action.payload.choice === 'save') return
    if (action.payload.choice === 'discard') canvas.clear()
  }
  if (action.command === 'switch_unit' || action.command === 'discard_draft') {
    const draft = frame.snapshot.drafts.find(d => d.draftId === action.payload.draftId)
    if (!draft?.draftId || !controls.canEdit || close) return
    if (action.command === 'switch_unit' && (draft.field !== 'heaterDuty' || !draft.canEdit)) return
  }
  if (action.command === 'edit_equipment') {
    const draft = equipmentRequest(action, frame.snapshot.drafts)
    if (!draft || !editable(frame, draft)) return
  }
  if (action.command === 'update_draft' &&
    frame.snapshot.drafts.some(d => d.draftId === action.payload.draftId && d.equipment)) return
  if (action.command === 'apply_draft') {
    const draft = frame.snapshot.drafts.find(d => d.submissionId === action.payload.submissionId)
    if (!draft?.submissionId || !draft.canEdit || !controls.canEdit || close) return
    if (action.payload.intent === 'dutyEnter' && !draft.canDutyEnter) return
  }
  if (action.command === 'compare_model_versions' || action.command === 'freeze_model_version' ||
      action.command === 'continue_model_version') {
    if (!allowsModelHistory(frame.snapshot, action, canvas.busy())) return
  }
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
  if (action.command === 'list_cases' || action.command === 'create_case' || action.command === 'create_blank_case' ||
    action.command === 'open_case' || action.command === 'preview_fork' || action.command === 'fork_case') {
    if (graph || !library || close || controls.phase !== 'idle') return
    if ((action.command === 'create_case' || action.command === 'create_blank_case') &&
      nameIssue(action.payload.name, library.entries)) return
    if (action.command === 'open_case' && !reviewedCase(library, action.payload)) return
    if (action.command === 'preview_fork' && !reviewedVersionSource(library, action.payload)) return
    if (action.command === 'fork_case') {
      const { fork } = library
      const { forkId, snapshotId, name } = action.payload
      if (!fork || !forkId || fork.forkId !== forkId || !reviewedVersionSource(library, fork) ||
        !fork.history.versions.some(version => version.snapshotId === snapshotId) || nameIssue(name, library.entries)) return
    }
    if (action.command === 'list_cases') requestedList = true
  }
  if (action.command === 'open_saved_copy' && !frame.snapshot.controls.canOpenSaved) return
  if (action.command === 'cancel_run' && action.payload.runId !== frame.snapshot.controls.runId) return
  const input = action.command === 'undo' || action.command === 'redo' ||
    action.command === 'cancel_run' || action.command === 'resume_auto'
    ? trace?.input(frame, action.command) : undefined
  dispatch(frame, action, undefined, input)
  return true
}

// A field names a kind of editor, not its owner. Bind local events to the
// exact rendered review. Only a receipt may advance to the next review.
function editable(frame: Frame, draft: DraftView) {
  const { drafts, controls, close, library } = frame.snapshot
  return drafts.includes(draft) && !!draft.draftId && draft.canEdit && controls.canEdit &&
    !close && !library?.delivery && !controls.topology?.preview && !basisLocked(frame.snapshot) &&
    (!controls.basis || draft.field !== 'feedTemperature' || !!frame.snapshot.package.bound)
}

function owns(typing: Typing, draft: DraftView) {
  return draft.unitId === typing.unitId && draft.field === typing.field && draft.feed?.streamId === typing.streamId
}

export function pendingInput(state: Status, draft: DraftView) {
  if (state.typing && owns(state.typing, draft) && state.frame?.snapshot.drafts.includes(draft)) return state.typing
}

export function reviewedOutlet(graph: GraphView | null, unitId: string) {
  const unit = graph?.units.find(u => u.id === unitId)
  const outlets = unit?.ports?.filter(p => p.kind === 'material' && p.direction === 'outlet')
  return outlets?.length === 1 ? outlets[0].streamId : null
}

function nextReview(before: Frame, frame: Frame, typing: Typing) {
  const previous = before.snapshot
  const { graph, drafts, library } = frame.snapshot
  if (!graph || before.sessionId !== frame.sessionId || before.viewId !== frame.viewId ||
      previous.graph?.documentId !== graph.documentId || previous.graph?.revision !== graph.revision ||
      previous.library?.active?.caseId !== library?.active?.caseId) return
  const draft = drafts.find(d => owns(typing, d))
  if (!draft || !editable(frame, draft)) return
  if (typing.equipment) {
    const old = previous.drafts.find(d => owns(typing, d))?.equipment
    const next = draft.equipment
    const previousOwner = previous.graph.units.find(u => u.id === typing.unitId)
    const owner = graph.units.find(u => u.id === typing.unitId)
    if (!old || !next || old.kind !== next.kind || old.mode !== next.mode ||
        old.appliedMode !== next.appliedMode || old.inletPressurePa !== next.inletPressurePa ||
        !sameEquipment(previousOwner, owner)) return
  }
  if (draft.feed && previous.controls.basis) {
    const before = previous.drafts.find(d => owns(typing, d))?.feed
    const after = draft.feed
    if (!before || before.fractions.length !== after.fractions.length ||
        before.fractions.some((f, i) => f.componentId !== after.fractions[i].componentId) ||
        previous.package.bound?.fingerprint !== frame.snapshot.package.bound?.fingerprint) return
  }
  if (reviewedOutlet(previous.graph, typing.unitId) !== reviewedOutlet(graph, typing.unitId)) return
  return draft
}

function sameTarget(a: FeedTarget, b: FeedTarget) {
  return a.kind === 'fraction' ? b.kind === 'fraction' && a.componentId === b.componentId : a.kind === b.kind
}

// A later field may already have focus while the previous one is awaiting
// Rust. Keep each pending value visible, including across unrelated replies.
function pendingText<T>(queue: Edits<T>, target: T, same: (a: T, b: T) => boolean) {
  for (let i = queue.length - 1; i >= 0; --i) {
    const { target: other, edit } = queue[i]
    if (same(other, target)) return edit.kind === 'replace' ? edit.text : undefined
  }
}

export function pendingFeedText(state: Status, draft: DraftView, target: FeedTarget) {
  return pendingText(pendingInput(state, draft)?.feed ?? [], target, sameTarget)
}

export function pendingEquipmentText(state: Status, draft: DraftView, target: EquipmentTarget) {
  return pendingText(pendingInput(state, draft)?.equipment ?? [], target, Object.is)
}

// Index zero is in flight. Never overwrite it or move a keystroke across
// an explicit restore or a unit switch.
function appendCell<T>(prior: Edits<T>, target: T, edit: FeedEdit, same: (a: T, b: T) => boolean) {
  const queue = prior.slice()
  const last = queue.at(-1)
  if (queue.length > 1 && last?.edit.kind === 'replace' && edit.kind === 'replace' &&
      same(last.target, target)) queue.pop()
  queue.push({ target, edit })
  return queue
}

function writeFeed(frame: Frame, draft: DraftView, queue: FeedQueue) {
  const { feed, draftId, unitId, field } = draft
  const item = queue[0]
  if (!item || !feed || !editable(frame, draft) || feed.unitId !== unitId) return false
  const { target } = item
  if (target.kind === 'fraction' && !feed.fractions.some(f => f.componentId === target.componentId)) return false
  dispatch(frame, { command: 'edit_feed', payload: { draftId, unitId, ...item } },
    { field, unitId, streamId: feed.streamId, text: '', feed: queue })
  return true
}

function enqueueFeed(draft: DraftView, target: FeedTarget, edit: FeedEdit) {
  const { frame } = status
  if (!frame || !draft.feed || !editable(frame, draft)) return
  if (!awaiting) {
    writeFeed(frame, draft, [{ target, edit }])
    return
  }
  const typing = pendingInput(status, draft)
  if (!typing?.feed) return
  const queue = appendCell(typing.feed, target, edit, sameTarget)
  publish({ ...status, typing: { ...typing, feed: queue } })
}

export const editFeed = (draft: DraftView, target: FeedTarget, text: string) =>
  enqueueFeed(draft, target, { kind: 'replace', text })
export const restoreFeed = (draft: DraftView, target: FeedTarget) => enqueueFeed(draft, target, { kind: 'restore' })
export const switchFeed = (draft: DraftView, target: FeedTarget, unit: string) =>
  enqueueFeed(draft, target, { kind: 'switch', unit })

// Mode changes are discrete. A pending cell edit cannot be replayed against
// a newly selected specification, even on the same equipment.
export function modeEquipment(draft: DraftView, mode: EquipmentMode) {
  if (!status.frame || !draft.equipment || !editable(status.frame, draft)) return false
  const { draftId, unitId } = draft
  return send({ command: 'edit_equipment', payload: { draftId, unitId, edit: { kind: 'mode', mode } } })
}

function writeEquipment(frame: Frame, draft: DraftView, typing: Typing) {
  const { equipment, draftId, unitId } = draft
  const first = typing.equipment?.[0]
  if (!equipment || !first || !editable(frame, draft)) return false
  const edit: EquipmentEdit = { kind: 'cell', ...first }
  if (!allowsEquipment(equipment, edit)) return false
  dispatch(frame, { command: 'edit_equipment', payload: { draftId, unitId, edit } }, typing)
  return true
}

function enterDuty(frame: Frame, draft: DraftView, text: string) {
  const { submissionId, equipment } = draft
  return !!submissionId && draft.canDutyEnter && equipment?.duty?.text === text &&
    sendReady(frame, { command: 'apply_draft', payload: { submissionId, intent: 'dutyEnter' } })
}

function enqueueEquipment(draft: DraftView, target: EquipmentTarget, edit: FeedEdit, enter = false) {
  const { frame } = status
  if (!frame || !draft.equipment || !editable(frame, draft) ||
      !allowsEquipment(draft.equipment, { kind: 'cell', target, edit })) return
  const previous = pendingInput(status, draft)
  const queue = previous?.equipment
  if (awaiting && (!queue || queue.some(item => item.edit.kind === 'switch'))) return
  const text = edit.kind === 'replace' ? edit.text : ''
  const apply = enter && target === 'duty' && draft.equipment.appliedMode === 'duty'
  if (apply && (pendingEquipmentText(status, draft, target) ?? draft.equipment.duty?.text) === text) {
    if (previous) publish({ ...status, typing: { ...previous, enter: true, text } })
    else enterDuty(frame, draft, text)
    return
  }
  const typing = {
    field: draft.field, unitId: draft.unitId, text, enter: apply,
    equipment: appendCell(queue ?? [], target, edit, Object.is),
  }
  if (!awaiting) writeEquipment(frame, draft, typing)
  else publish({ ...status, typing })
}

export const editEquipment = (draft: DraftView, target: EquipmentTarget, text: string, enter = false) =>
  enqueueEquipment(draft, target, { kind: 'replace', text }, enter)
export const restoreEquipment = (draft: DraftView, target: EquipmentTarget) =>
  enqueueEquipment(draft, target, { kind: 'restore' })
export const switchEquipment = (draft: DraftView, target: EquipmentTarget, unit: string) =>
  enqueueEquipment(draft, target, { kind: 'switch', unit })

// Never enqueue a table behind keystrokes or rebind it to a newer review.
export function pasteFeed(draftId: string, feed: FeedDraftView, edit: PasteEdit) {
  const frame = status.frame
  if (!frame || awaiting) return false
  const draft = frame.snapshot.drafts.find(d => d.draftId === draftId && d.unitId === feed.unitId && d.feed === feed)
  if (!draft || !editable(frame, draft)) return false
  if (edit.kind === 'accept' || edit.kind === 'cancel') {
    if (feed.paste?.previewId !== edit.previewId) return false
    if (edit.kind === 'accept' && (!feed.paste.valid || !feed.paste.rows[edit.index])) return false
  }
  if (edit.kind === 'revert' && (!feed.canRevertPaste || feed.paste)) return false
  const { unitId, streamId } = feed
  dispatch(frame, { command: 'paste_feed', payload: { draftId, unitId, streamId, edit } })
  return true
}

function write(frame: Frame, draft: DraftView, typing: Typing) {
  const { field, text } = typing
  if (field === 'equipment') return false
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
export function edit(draft: DraftView, text: string, enter = false) {
  const { frame } = status
  if (!frame || draft.feed || draft.equipment || !editable(frame, draft)) return
  const previous = pendingInput(status, draft)
  if (awaiting && !previous) return
  const typing = { field: draft.field, unitId: draft.unitId, text, enter }
  if (trace && enter && draft.field === 'heaterDuty') {
    trace.enter(frame, typing, !!awaiting || draft.text !== text)
  }
  if (!awaiting) {
    if (!write(frame, draft, typing)) trace?.superseded(typing)
  } else {
    trace?.superseded(previous)
    publish({ ...status, typing })
  }
}

// A new composition supersedes Enter even before its first input event.
// Never replace the last confirmed text with an intermediate IME string.
export function cancelPendingEnter(draft: DraftView) {
  const typing = pendingInput(status, draft)
  if (typing?.enter) {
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
    canvas.clear()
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
      canvas.clear()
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
  const own = sent && sent.requestId === reply.requestId
  const returned = own && sent.action.command === 'resolve_close' &&
    sent.action.payload.choice === 'return' && reply.outcome === 'cancelled'
  const ok = reply.outcome === 'accepted' || returned
  layoutReceipt = before && own && ok && !reply.diagnostic &&
    (sent.action.command === 'set_viewport' || sent.action.command === 'move_unit') &&
    sent.sessionId === frame.sessionId && sent.viewId === frame.viewId &&
    before.snapshot.library?.active?.caseId === frame.snapshot.library?.active?.caseId &&
    before.snapshot.graph?.documentId === frame.snapshot.graph?.documentId &&
    before.snapshot.graph?.revision === frame.snapshot.graph?.revision
    ? {
        frame, editId: before.snapshot.controls.topology?.editId,
        placeId: sent.action.command === 'set_viewport' ? before.snapshot.controls.layout?.placeId : null,
      } : undefined
  canvas.adopt(frame, !!own && !!ok, !ok || !!reply.diagnostic)
  let typing = status.typing
  const review = typing && before && nextReview(before, frame, typing)
  if (!before || before.sessionId !== frame.sessionId || sent?.requestId === reply.requestId) {
    window.clearTimeout(deadline)
    awaiting = null
    recovery = null
    const accepted = sent && sent.requestId === reply.requestId && reply.outcome === 'accepted' &&
      sent.sessionId === frame.sessionId && sent.viewId === frame.viewId
    if (typing?.equipment && sent?.action.command === 'edit_equipment' &&
        (typing.equipment.length > 1 || typing.enter)) {
      const { edit } = sent.action.payload
      if (accepted && !reply.diagnostic && review && edit.kind === 'cell' && (edit.edit.kind !== 'replace' ||
          review.equipment?.[edit.target]?.text === edit.edit.text)) {
        if (typing.equipment.length === 1) {
          if (enterDuty(frame, review, typing.text)) return
        } else if (writeEquipment(frame, review, { ...typing, equipment: typing.equipment.slice(1) })) return
      } else {
        publish({ frame, pending: false, error: (reply.diagnostic?.message ?? '设备规格已变更') +
          '。后续输入未发送，请复核设备草稿。' })
        return
      }
    }
    if (typing?.feed && sent?.action.command === 'edit_feed' && typing.feed.length > 1) {
      if (accepted && review && writeFeed(frame, review, typing.feed.slice(1))) return
      publish({ frame, pending: false, error: (reply.diagnostic?.message ?? '进料编辑已过期') +
        '。后续输入未发送，请复核进料草稿。' })
      return
    }
    if (typing && accepted && review && sent.action.command === 'update_draft' &&
        review.text === sent.action.payload.text && write(frame, review, typing)) return
    trace?.superseded(typing)
    typing = undefined
  } else if (typing && (!review || !sent || (sent.action.command !== 'edit_feed' && sent.action.command !== 'edit_equipment' &&
      sent.action.command !== 'update_draft') || review.draftId !== sent.action.payload.draftId)) {
    // Invalidation is permanent even if the owner reappears before the reply.
    trace?.superseded(typing)
    publish({ frame, pending: true, error: '规格已变更，后续输入未发送，请复核草稿。' })
    return
  }
  const error = reply.diagnostic
    ? reply.diagnostic.message + ' · ' + reply.diagnostic.code
    : undefined
  if (!awaiting && !error && flushCanvas(frame)) return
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
