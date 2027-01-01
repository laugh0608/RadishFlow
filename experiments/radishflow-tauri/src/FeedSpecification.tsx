import { useLayoutEffect, useState, type ClipboardEvent } from 'react'
import { basisLocked } from './basisProtocol'
import { Icon } from './Icon'
import { CompositionPaste } from './CompositionPaste'
import { SpecificationInput, Units, focusField, type Preedit } from './SpecificationInput'
import { pasteFeed, pendingFeedText, pendingInput, send, type current } from './connection'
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
  const editor = { draft, status, activate, readOnly, preedit, setPreedit }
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
    <div className="card-scroll spec spec-fields feed-spec" tabIndex={0}>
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
        <SpecificationInput {...editor} field={field} onPaste={e => paste(e, field)} />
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
          <SpecificationInput {...editor} field={field} onPaste={e => paste(e, field)} />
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
