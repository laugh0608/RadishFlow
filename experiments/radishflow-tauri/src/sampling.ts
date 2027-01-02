// Per-document observations only. Never keep the payload, a draft, a diagnostic
// or any reference to the Workbench state after taking a sample.
import { valueText } from './streamValues.ts'
import type { Channel } from '@tauri-apps/api/core'
import type { Action, Frame, Phase, Reply, Request } from './protocol.ts'

const LIMIT = 4096
type Delivery = 'arrival' | 'adopted' | 'ignored' | 'rejected' | 'recovery'
type Commit = 'commit_readings' | 'commit_placeholders' | 'commit_unobserved'
type Kind = Delivery | Commit | 'input' | 'queued' | 'superseded' | 'disconnected'
  | 'invoke' | 'invoke_ok' | 'invoke_error'

type Fields = {
  view?: string | null, session?: string | null, request?: string | null,
  run?: string | null, result?: string | null, phase?: Phase, seq?: number,
  action?: Action['command'], bytes?: number, channel?: number, input?: number
}
type Row = Fields & { event: Kind, us: number }
type Snapshot = { page: string, rows: Row[], pending: number, dropped: number }
type Args = { request: Request } | { page: string, replies: Channel<Reply> }

declare global {
  interface Window {
    __RF_TRACE__?: boolean
    __RF_READ_TRACE__?: () => Snapshot
  }
}

function id(value?: string | null) {
  if (typeof value !== 'string' || !/^(0|[1-9][0-9]{0,19})$/.test(value)) return null
  return value.length < 20 || value <= '18446744073709551615' ? value : null
}

function state(frame: Frame): Fields {
  const { controls, result } = frame.snapshot
  return {
    view: id(frame.viewId), session: id(frame.sessionId), seq: frame.sequence,
    run: id(controls.runId), result: id(result?.resultId), phase: controls.phase,
  }
}

// Check what React committed to the two fixed sample outlets. Reading the
// DOM does not establish visibility, clipping or a WindowServer timestamp.
function outlets(frame: Frame, root: HTMLElement | null): Commit {
  const { graph, result, close } = frame.snapshot
  if (!root || !graph || close || (result && !id(result.resultId))) return 'commit_unobserved'
  for (const key of ['s-vap', 's-liq']) {
    const node = root.querySelector(`[data-pfd-flow="${key}"]`)
    const value = result?.readings?.streams?.find(s => s.id === key)?.totalMolarFlowMolS
    if (!node || (result && !Number.isFinite(value))) return 'commit_unobserved'
    if (node.textContent !== valueText(value, 4) + ' mol/s') return 'commit_unobserved'
  }
  return result ? 'commit_readings' : 'commit_placeholders'
}

export function startTrace(page: string, channel: number, waiting: () => boolean) {
  if (window.__RF_TRACE__ !== true || !id(page) || page === '0') return
  const rows: Row[] = []
  const encoder = new TextEncoder()
  // Queue identity stays outside the editable state. Do not retain the draft.
  const enters = new WeakMap<object, number>()
  let dropped = 0
  let outstanding = 0
  let serial = 0
  function record(event: Kind, fields: Fields = {}) {
    if (rows.length === LIMIT || (fields.seq !== undefined &&
        (!Number.isSafeInteger(fields.seq) || fields.seq < 0))) {
      dropped++
      return
    }
    rows.push({ us: Math.floor(performance.now() * 1000), event, ...fields })
  }
  window.__RF_READ_TRACE__ = () => ({
    page, rows: rows.slice(), dropped, pending: outstanding + Number(waiting()),
  })
  return {
    input(frame: Frame, action: Action['command']) {
      const input = ++serial
      record('input', { ...state(frame), action, input })
      return input
    },
    enter(frame: Frame, typing: object, queued: boolean) {
      const input = this.input(frame, 'apply_draft')
      enters.set(typing, input)
      if (queued) record('queued', { input })
    },
    associated(typing: object) { return enters.get(typing) },
    superseded(typing?: object) {
      const input = typing && enters.get(typing)
      if (input) record('superseded', { input })
    },
    disconnected() { record('disconnected') },
    // JSON.stringify uses the Channel's own toJSON marker. These are the
    // UTF-8 argument bytes, excluding transport headers, retries and framing.
    invoking(args: Args, input?: number) {
      const fields: Fields = 'request' in args ? {
        request: id(args.request.requestId), view: id(args.request.viewId),
        session: id(args.request.sessionId), action: args.request.action.command, input,
      } : { action: 'attach_workbench', request: '1', channel }
      outstanding++
      if (rows.length === LIMIT) dropped++
      else record('invoke', { ...fields, bytes: encoder.encode(JSON.stringify(args)).byteLength })
      return {
        ok() {
          outstanding--
          record('invoke_ok', fields)
        },
        error() {
          outstanding--
          record('invoke_error', fields)
        },
      }
    },
    reply(event: Delivery, reply: Reply, frame?: Frame) {
      record(event, {
        view: id(reply.viewId), session: id(reply.sessionId), request: id(reply.requestId),
        seq: reply.sequence, channel, ...(frame && state(frame)),
      })
    },
    commit(frame: Frame | null, root: HTMLElement | null) {
      if (rows.length === LIMIT) dropped++
      else if (frame) record(outlets(frame, root), state(frame))
      else record('commit_unobserved')
    },
  }
}
