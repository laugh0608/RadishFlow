import { useLayoutEffect, useRef, useState, type ClipboardEventHandler, type Dispatch, type SetStateAction } from 'react'
import { Icon } from './Icon'
import { draftComposition } from './draftComposition'
import {
  cancelPendingEnter, editEquipment, editFeed, pendingEquipmentText, pendingFeedText,
  restoreEquipment, restoreFeed, switchEquipment, switchFeed, type current,
} from './connection'
import type { DraftView, EquipmentTarget, FeedCell, FeedTarget } from './protocol'
import './specificationInput.css'

export type Preedit = { id: string, text: string } | null
export type NumericField = {
  id: string
  label: string
  cell: FeedCell
  target: FeedTarget | EquipmentTarget
}

type Editor = {
  draft: DraftView
  field: NumericField
  status: ReturnType<typeof current>
  activate: (index: number) => void
  readOnly: boolean
  preedit: Preedit
  setPreedit: Dispatch<SetStateAction<Preedit>>
  onPaste?: ClipboardEventHandler<HTMLInputElement>
  placeholder?: string
  dutyEnter?: boolean
}

export function focusField(id: string) {
  const input = document.getElementById(id) as HTMLInputElement | null
  input?.focus()
  input?.select()
}

export function SpecificationInput({
  field, draft, status, activate, readOnly, preedit, setPreedit, onPaste, placeholder, dutyEnter,
}: Editor) {
  const { id, target, cell } = field
  const review = useRef(draft)
  useLayoutEffect(() => { review.current = draft }, [draft])
  const [ime] = useState(() => draftComposition(
    text => setPreedit(old => text !== null ? { id, text } : old?.id === id ? null : old),
    text => typeof target === 'string'
      ? editEquipment(review.current, target, text)
      : editFeed(review.current, target, text),
    () => cancelPendingEnter(review.current),
  ))
  useLayoutEffect(() => () => ime.dispose(), [ime])
  useLayoutEffect(() => {
    if (readOnly) {
      ime.dispose()
      setPreedit(old => old?.id === id ? null : old)
    }
  }, [id, readOnly, setPreedit, ime])

  const preview = preedit?.id === id ? preedit.text : typeof target === 'string'
    ? pendingEquipmentText(status, draft, target) : pendingFeedText(status, draft, target)
  const error = preview === undefined && cell.error
  return <>
    <input id={id} type="text" spellCheck={false} autoComplete="off" readOnly={readOnly}
      aria-label={field.label + ' (' + cell.unit + ')'}
      aria-invalid={!!error} aria-describedby={error ? id + '-error' : 'draft-help'}
      value={preview ?? cell.text} title={cell.applied ? '已应用 ' + cell.applied + ' ' + cell.unit : '尚未填写'}
      placeholder={placeholder} onPaste={onPaste}
      onChange={e => ime.input(e.currentTarget.value, (e.nativeEvent as InputEvent).isComposing)}
      onCompositionStart={e => ime.start(e.currentTarget.value)}
      onCompositionEnd={e => ime.end(e.currentTarget.value, e.data)}
      onBlur={ime.blur}
      onKeyUp={ime.keyUp}
      onKeyDown={e => {
        if (preedit || e.repeat || e.nativeEvent.isComposing || e.keyCode === 229) return
        if (e.key === 'Escape') {
          e.preventDefault()
          if (!readOnly && (cell.dirty || preview !== undefined)) {
            if (typeof target === 'string') restoreEquipment(draft, target)
            else restoreFeed(draft, target)
          }
          activate(0)
        } else if (!readOnly && ime.enter(e.nativeEvent)) {
          e.preventDefault()
          if (target === 'duty' && dutyEnter) {
            editEquipment(draft, target, e.currentTarget.value, true)
            return
          }
          const inputs = Array.from(e.currentTarget.closest('.spec')!.querySelectorAll('input'))
          focusField(inputs[(inputs.indexOf(e.currentTarget) + 1) % inputs.length].id)
        }
      }} />
    {error && <button className="spec-error" id={id + '-error'} onClick={() => focusField(id)}>
      <Icon name="warn" />{error}
    </button>}
  </>
}

export function Units({ draft, field, disabled }: { draft: DraftView, field: NumericField, disabled: boolean }) {
  const { id, target, label, cell } = field
  const fraction = typeof target !== 'string' && target.kind === 'fraction'
  return <select id={fraction ? 'feed-composition-unit' : id + '-unit'}
    aria-label={fraction ? '整列摩尔组成单位' : label + '单位'} value={cell.unit} disabled={disabled}
    onKeyDown={e => e.stopPropagation()}
    onChange={e => {
      const next = e.currentTarget.value
      focusField(id)
      if (next === cell.unit) return
      if (typeof target === 'string') switchEquipment(draft, target, next)
      else switchFeed(draft, target, next)
    }}>
    {cell.units.map(u => <option key={u} value={u}>{u}</option>)}
  </select>
}
