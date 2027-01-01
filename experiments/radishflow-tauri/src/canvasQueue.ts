// The host serializes all edits. Only a hand-operated camera can be coalesced:
// device creation and movement are always single reviewed requests.
import { validPoint, validViewport } from './protocol.ts'
import type { CanvasAction, CanvasLayout, Frame, Request } from './protocol.ts'

export function allowsCanvas(frame: Frame, action: CanvasAction) {
  const { graph, library, close, controls: c } = frame.snapshot
  const l = c.layout
  if (!library?.active?.authoring || !graph || close || c.phase !== 'idle' || !c.canEdit || !l?.editId) return false
  switch (action.command) {
    case 'place_unit': {
      const p = action.payload
      return !!l.placeId && p.placeId === l.placeId && !c.pendingDrafts && validPoint(p) &&
        ['feed', 'heater', 'valve', 'flash_drum'].includes(p.kind)
    }
    case 'move_unit': {
      const p = action.payload
      return p.editId === l.editId && validPoint(p) && graph.units.some(u => u.id === p.unitId)
    }
    case 'set_viewport':
      return action.payload.editId === l.editId && validViewport(action.payload.viewport)
  }
}

type Finish = 'save_copy' | 'close_case'
type Queued = { frame: Frame, viewport?: CanvasLayout['viewport'], finish?: Finish }
type Next = Extract<Request['action'], { command: 'set_viewport' | Finish }>

export function canvasQueue(flush: () => void) {
  let queued: Queued | undefined
  let timer: number | undefined
  let drag: symbol | undefined

  // Don't let a wheel debounce revoke a live drag's edit grant. Releasing the
  // pointer may synchronously submit the drag or pan before this queue resumes.
  function beginDrag() {
    const owner = Symbol()
    drag = owner
    return () => queueMicrotask(() => {
      if (drag !== owner) return
      drag = undefined
      flush()
    })
  }

  function stop() {
    window.clearTimeout(timer)
    timer = undefined
  }

  function clear() {
    stop()
    drag = undefined
    queued = undefined
  }

  function viewport(frame: Frame, viewport: CanvasLayout['viewport']) {
    if (queued?.finish && !drag) return false
    stop()
    queued = { frame, viewport, finish: queued?.finish }
    if (queued.finish) return true
    timer = window.setTimeout(() => {
      timer = undefined
      flush()
    }, 100)
    return true
  }

  // A save immediately after a drag/wheel gesture must refer to its *receipt*,
  // not the previous save token. Never carry a close or save across a switch.
  function finish(frame: Frame, pending: Request | null, command: Finish) {
    if (!queued && !pending && !drag) return false
    if (pending && !['place_unit', 'move_unit', 'set_viewport', 'confirm_topology', 'undo', 'redo']
      .includes(pending.action.command)) return false
    if (queued?.finish && queued.finish !== command) return false
    if (!frame.snapshot.controls.layout || frame.snapshot.close) return false
    stop()
    queued ??= { frame }
    queued.finish ??= command
    flush()
    return true
  }

  function adopt(frame: Frame, accepted: boolean, failed: boolean) {
    if (!queued) return
    const before = queued.frame
    const s = frame.snapshot
    if (failed || !s.controls.layout || frame.viewId !== before.viewId ||
        frame.sessionId !== before.sessionId || s.graph?.documentId !== before.snapshot.graph?.documentId ||
        s.library?.active?.caseId !== before.snapshot.library?.active?.caseId) return clear()
    // A native close bypasses our command queue and revokes all edit tokens.
    // Keep the last wheel position until the user explicitly returns or discards.
    if (s.close && queued.viewport !== undefined) {
      stop()
      queued = { frame, viewport: queued.viewport }
      return
    }
    if (!s.controls.layout.editId || (!accepted && s.controls.layout.editId !== before.snapshot.controls.layout?.editId)) {
      return clear()
    }
    queued.frame = frame
  }

  function next(frame: Frame): Next | undefined {
    if (!queued || drag || queued.frame !== frame || timer !== undefined || frame.snapshot.close) return
    const { viewport, finish } = queued
    const { layout, saveId, dirty } = frame.snapshot.controls
    if (viewport !== undefined && layout?.editId) {
      queued = finish && { frame, finish }
      return { command: 'set_viewport', payload: { editId: layout.editId, viewport } }
    }
    clear()
    if (finish === 'close_case') return { command: finish }
    if (finish && saveId && (dirty || layout?.dirty)) return { command: finish, payload: { saveId } }
  }

  return {
    clear, beginDrag, viewport, finish, adopt, next,
    pending: () => !!queued,
    busy: () => !!drag || !!queued,
  }
}
