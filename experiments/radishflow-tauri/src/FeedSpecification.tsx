import { useLayoutEffect, useRef, useState, type ClipboardEvent, type Dispatch, type SetStateAction } from 'react'
import { basisLocked } from './basisProtocol'
import { Icon } from './Icon'
import { CompositionPaste } from './CompositionPaste'
import { draftComposition } from './draftComposition'
import {
  cancelPendingEnter, editFeed, pasteFeed, pendingFeedText, pendingInput, restoreFeed, send, switchFeed, type current,
} from './connection'
import { isTablePaste, pasteTooLarge, type PasteEdit } from './feedPaste'
import { feedFields, feedTotal, type FeedField } from './feedReview'
import type { DraftView, FeedDraftView, Snapshot, StreamView } from './protocol'
import './feedSpecification.css'

type Props = {
  draft: DraftView
  feed: FeedDraftView
  stream: StreamView
  snapshot: Snapshot
  status: ReturnType<typeof current>
  activate: (index: number) => void
}

type Preedit = { id: string, text: string } | null
type Editor = {
  draft: DraftView
  field: FeedField
  status: Props['status']
  activate: Props['activate']
  readOnly: boolean
  preedit: Preedit
  setPreedit: Dispatch<SetStateAction<Preedit>>
  paste: (e: ClipboardEvent<HTMLInputElement>, field: FeedField) => void
}

function focusField(id: string) {
  const input = document.getElementById(id) as HTMLInputElement | null
  input?.focus()
  input?.select()
}

function FeedInput({ field, draft, status, activate, readOnly, preedit, setPreedit, paste }: Editor) {
  const { id, target, cell } = field
  const review = useRef(draft)
  useLayoutEffect(() => { review.current = draft }, [draft])
  const [ime] = useState(() => draftComposition(
    text => setPreedit(old => text !== null ? { id, text } : old?.id === id ? null : old),
    text => editFeed(review.current, target, text),
    () => cancelPendingEnter(review.current),
  ))
  useLayoutEffect(() => () => ime.dispose(), [ime])
  useLayoutEffect(() => {
    if (readOnly) {
      ime.dispose()
      setPreedit(old => old?.id === id ? null : old)
    }
  }, [id, readOnly, setPreedit, ime])

  const preview = preedit?.id === id ? preedit.text : pendingFeedText(status, draft, target)
  const error = preview === undefined && cell.error
  return <>
    <input id={id} type="text" spellCheck={false} autoComplete="off" readOnly={readOnly}
      aria-label={field.label + ' (' + cell.unit + ')'}
      aria-invalid={!!error} aria-describedby={error ? id + '-error' : 'draft-help'}
      value={preview ?? cell.text} title={cell.applied ? '已应用 ' + cell.applied + ' ' + cell.unit : '尚未填写'}
      onPaste={e => paste(e, field)}
      onChange={e => ime.input(e.currentTarget.value, (e.nativeEvent as InputEvent).isComposing)}
      onCompositionStart={e => ime.start(e.currentTarget.value)}
      onCompositionEnd={e => ime.end(e.currentTarget.value, e.data)}
      onBlur={ime.blur}
      onKeyUp={ime.keyUp}
      onKeyDown={e => {
        if (preedit || e.repeat || e.nativeEvent.isComposing || e.keyCode === 229) return
        if (e.key === 'Escape') {
          e.preventDefault()
          if (!readOnly && (cell.dirty || preview !== undefined)) restoreFeed(draft, target)
          activate(0)
        } else if (!readOnly && ime.enter(e.nativeEvent)) {
          e.preventDefault()
          const inputs = Array.from(e.currentTarget.closest('.feed-spec')!.querySelectorAll('input'))
          focusField(inputs[(inputs.indexOf(e.currentTarget) + 1) % inputs.length].id)
        }
      }} />
    {error && <button className="feed-error" id={id + '-error'} onClick={() => focusField(id)}>
      <Icon name="warn" />{error}
    </button>}
  </>
}

function Units({ draft, field, disabled }: { draft: DraftView, field: FeedField, disabled: boolean }) {
  const { id, target, label, cell } = field
  const fraction = target.kind === 'fraction'
  return <select id={fraction ? 'feed-composition-unit' : id + '-unit'}
    aria-label={fraction ? '整列摩尔组成单位' : label + '单位'} value={cell.unit} disabled={disabled}
    onKeyDown={e => e.stopPropagation()}
    onChange={e => {
      const next = e.currentTarget.value
      focusField(id)
      if (next !== cell.unit) switchFeed(draft, target, next)
    }}>
    {cell.units.map(u => <option key={u} value={u}>{u}</option>)}
  </select>
}

export function FeedSpecification({ draft, feed, stream, snapshot, status, activate }: Props) {
  const { diagnostic, draftId, submissionId } = draft
  const { states, fractions, changed } = feedFields(feed, snapshot.graph?.components ?? [])
  const [preedit, setPreedit] = useState<Preedit>(null)
  const [dialog, setDialog] = useState<{ draftId: string, anchor: string, initialText: string }>()
  const [notice, setNotice] = useState('')
  const basis = snapshot.controls.basis
  const review = basis?.reviews.find(row => row.unitId === feed.unitId && row.streamId === feed.streamId)
  const stored = stream.feed?.overallMoleFractions
  const applied = review ? '待复核' : !stored ? '待配置' :
    fractions.some(f => !Object.hasOwn(stored, f.target.componentId)) ? '待补全' : '已应用'
  const busy = !!status.pending || !!preedit
  const editable = snapshot.controls.canEdit && draft.canEdit && !snapshot.close && !snapshot.library?.delivery &&
    !basisLocked(snapshot) && (!basis || !!snapshot.package.bound)
  const pendingEdit = pendingInput(status, draft)?.feed?.[0]?.edit
  const readOnly = !editable || (!!status.pending && (!pendingEdit || pendingEdit.kind === 'switch'))
  const editor = { draft, status, activate, readOnly, preedit, setPreedit, paste }
  const invalid = [...states, ...fractions].some(f => f.cell.error)
  const compositionPending = fractions.some(f =>
    f.id === preedit?.id || pendingFeedText(status, draft, f.target) !== undefined)
  const compositionError = !compositionPending && !feed.normalized
  const message = !busy && (!draft.canEdit || (!invalid && !compositionError)) ? diagnostic : null
  const locked = busy || !editable

  useLayoutEffect(() => {
    if (dialog && (!editable || dialog.draftId !== draftId)) {
      setDialog(undefined)
      setNotice('进料规格已变更，请重新粘贴。')
    }
  }, [dialog, draftId, editable])

  function request(edit: PasteEdit) {
    const sent = pasteFeed(draftId, feed, edit)
    setNotice(sent ? '' : '当前进料正在更新，请核对草稿后重试。')
    return sent
  }

  function preview(anchor: string, text: string, sourceUnit: string) {
    const componentIds = feed.fractions.map(f => f.componentId)
    return request({ kind: 'preview', anchor, componentIds, sourceUnit, text })
  }

  function paste(e: ClipboardEvent<HTMLInputElement>, field: FeedField) {
    const text = e.clipboardData.getData('text/plain')
    if (!isTablePaste(text)) return
    e.preventDefault()
    if (locked) return setNotice('请先完成当前编辑，再粘贴组成。')
    if (field.target.kind !== 'fraction') return setNotice('请从摩尔组成格开始粘贴表格。')
    if (pasteTooLarge(text)) return setNotice('粘贴文本不能超过 256 KiB。')
    const anchor = field.target.componentId
    if (preview(anchor, text, field.cell.unit)) setDialog({ draftId, anchor, initialText: text })
  }

  return <>
    {dialog && dialog.draftId === draftId && editable && <CompositionPaste
      feed={feed} components={snapshot.graph?.components ?? []} streamTag={stream.tag}
      anchor={dialog.anchor} initialText={dialog.initialText} pending={busy} error={notice || status.error}
      preview={(text, unit) => preview(dialog.anchor, text, unit)}
      accept={(previewId, index) => {
        if (request({ kind: 'accept', previewId, index })) setDialog(undefined)
      }}
      cancel={() => {
        if (feed.paste) request({ kind: 'cancel', previewId: feed.paste.previewId })
        setDialog(undefined)
      }} />}
    <div className="card-scroll spec feed-spec" tabIndex={0}>
      <h3>进料条件 <span className={changed ? 'changed' : ''}>
        {stream.tag} · {changed ? '已改 ' + changed + ' 项' : preedit || pendingEdit ? '编辑中' : applied}
      </span></h3>
      {review && <div className="review-feed" role="status">
        进料来源已变化。请核对温压、流量与组成，有修改时请整组应用。
        <button id="confirm-feed-review" disabled={locked || !review.reviewId || !!status.queuedView || draft.dirty}
          onClick={() => review.reviewId && send({ command: 'confirm_feed_review', payload: { reviewId: review.reviewId } })}>
          数值不变，确认当前规格
        </button>
      </div>}
      {states.map(field => <div key={field.id} className="feed-state">
        <label htmlFor={field.id}>{field.label}</label>
        <FeedInput {...editor} field={field} />
        <Units draft={draft} field={field} disabled={locked} />
        {field.cell.dirty && <small className="changed">
          {field.cell.applied ? '已应用 ' + field.cell.applied + ' ' + field.cell.unit : '原值为空'}
        </small>}
      </div>)}
      <div className="feed-mixture">
        <h3>摩尔组成</h3><small>已应用</small>
        {fractions[0] && <Units draft={draft} field={fractions[0]} disabled={locked} />}
      </div>
      <div className="feed-paste-actions">
        <button id="paste-feed" disabled={locked || !fractions.length} onClick={() => {
          setNotice('')
          setDialog({ draftId, anchor: fractions[0].target.componentId, initialText: '' })
        }}><Icon name="table" />粘贴组成</button>
        {feed.canRevertPaste && <button id="revert-paste" disabled={locked}
          onClick={() => request({ kind: 'revert' })}>撤回本次粘贴</button>}
      </div>
      {notice && <div role="alert" className="feed-error">{notice}</div>}
      {fractions.map(field => {
        const { cell, target, label, id } = field
        return <div className="feed-fraction" key={id} data-component-id={target.componentId}>
          <label htmlFor={id} title={target.componentId}>{label}</label>
          <small className={cell.dirty ? 'changed' : ''}>{cell.applied}</small>
          <FeedInput {...editor} field={field} />
        </div>
      })}
      <div id="feed-total" aria-live="polite">
        {compositionPending ? '正在核对组成…' : compositionError && fractions[0] ?
          <button className="feed-error" onClick={() =>
            focusField((fractions.find(f => f.cell.error) ?? fractions[0]).id)}>
            <Icon name="warn" />{feedTotal(feed)}
          </button> : feedTotal(feed)}
      </div>
      <div id="draft-help" className={message ? 'invalid' : ''} aria-live="polite">
        {preedit ? '正在组字，确认候选词后再应用规格。' : message ? message.message + ' · ' + message.code :
          <>Enter 切换到下一项，Esc 还原当前项。
            {!!snapshot.controls.pendingDrafts && <div>保存仅写入已应用的规格。</div>}
          </>}
      </div>
    </div>
    <footer className="card-actions">
      <button className="link" onClick={() => activate(1)}><Icon name="table" />设备结果</button>
      <span className="grow" />
      <button id="discard-draft"
        disabled={busy || !draftId || !snapshot.controls.canEdit || !!snapshot.close || (!draft.dirty && draft.canEdit)}
        onClick={() => send({ command: 'discard_draft', payload: { draftId } })}>放弃草稿</button>
      <button id="apply" className="primary" disabled={locked || invalid || !feed.normalized || !submissionId}
        onClick={() => submissionId && send({ command: 'apply_draft', payload: { submissionId, intent: 'apply' } })}>
        <Icon name="check" />应用规格
      </button>
    </footer>
  </>
}
