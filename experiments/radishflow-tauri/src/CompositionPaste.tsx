import { useLayoutEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Icon } from './Icon'
import { Modal } from './Modal'
import { pasteTooLarge } from './feedPaste'
import { feedTotal } from './feedReview'
import type { ComponentView, FeedDraftView, PastePreview } from './protocol'
import './compositionPaste.css'

type Props = {
  feed: FeedDraftView
  components: ComponentView[]
  streamTag: string
  anchor: string
  initialText: string
  pending: boolean
  error?: string
  preview: (text: string, sourceUnit: string) => void
  accept: (previewId: string, index: number) => void
  cancel: () => void
}

function PasteTable({ feed, names, review, selected, choose }: {
  feed: FeedDraftView, names: Map<string, string>, review: PastePreview,
  selected?: number, choose: (index: number) => void
}) {
  const many = review.rows.length > 1
  const current = new Map(feed.fractions.map(f => [f.componentId, f.text]))
  return <div className="paste-scroll" role="region" tabIndex={0} aria-label="组成变更预览">
    <table id="paste-preview" style={{ minWidth: feed.fractions.length * 120 + 250 }}>
      <thead><tr>
        <th scope="col">{many ? '来源行' : '组成'}<small>当前草稿</small></th>
        {feed.fractions.map(({ componentId, text }) => <th key={componentId} scope="col" title={componentId}>
          {names.get(componentId) || componentId}
          <small>{text.trim() ? text : '空白'}</small>
        </th>)}
        <th scope="col">核对合计<small>{feedTotal(feed)}</small></th>
      </tr></thead>
      <tbody>{review.rows.map(({ cells, total, normalized }, index) =>
        <tr key={index} className={many && selected === index ? 'paste-chosen' : undefined}>
          <th scope="row">{many ? <label>
            <input type="radio" name="paste-row" value={index} checked={selected === index}
              aria-label={'选择第 ' + (index + 1) + ' 行配方'} disabled={!review.valid}
              onChange={() => choose(index)} />
            {index + 1}
          </label> : '填入后'}</th>
          {cells.map(({ componentId, text, error, sourceRow, sourceColumn }) => {
            const source = sourceRow === null ? '原草稿'
              : '第 ' + sourceRow + ' 行第 ' + sourceColumn + ' 列 · ' + review.sourceUnit
            return <td key={componentId} data-source-row={sourceRow} data-source-column={sourceColumn}
              title={source + ' · ' + componentId} aria-invalid={!!error}>
              <span className={current.get(componentId) === text ? undefined : 'paste-change'}>
                {text.trim() ? text : '空白'}
              </span>
              {error && <small className="paste-error">{source} · {error}</small>}
              {!error && sourceRow === null && <small>保留草稿</small>}
            </td>
          })}
          <td aria-invalid={!normalized}>
            {feedTotal({ ...feed, total, normalized })}
          </td>
        </tr>)}</tbody>
    </table>
  </div>
}

function reviewMessage(review: PastePreview | undefined, selected: number | undefined, hasText: boolean) {
  if (!review) return hasText ? '内容已更改，请重新预览。'
    : '支持横向、纵向或多行完整配方。请复制不含表头的数值，用制表符分列。'
  if (!review.valid) return '整批校验未通过，请修正后重新预览。'
  if (selected === undefined) return '共 ' + review.rows.length + ' 份配方，请选择一行。'
  return (review.rows.length > 1 ? '已选第 ' + (selected + 1) + ' 行。' : '') + '填入后仍需应用规格。'
}

export function CompositionPaste({ feed, components, streamTag, anchor, initialText,
  pending, error, preview, accept, cancel }: Props) {
  const input = useRef<HTMLTextAreaElement>(null)
  const [text, setText] = useState(initialText)
  const [localError, setLocalError] = useState('')
  const [unreviewed, setUnreviewed] = useState(!initialText)
  const [composing, setComposing] = useState(false)
  const [choice, setChoice] = useState<{ id: string, index: number }>()
  const { unit, units } = feed.fractions[0]
  const [source, setSource] = useState(unit)
  const names = new Map(components.map(c => [c.id, c.name]))
  useLayoutEffect(() => input.current?.focus(), [])

  function edit(next: string) {
    setUnreviewed(true)
    if (pasteTooLarge(next)) {
      setLocalError('来源文本超过 256 KiB，已保留之前的内容。')
      return false
    }
    setLocalError('')
    setText(next)
    return true
  }

  function request(next: string, sourceUnit: string) {
    if (pending || composing || !edit(next)) return
    setSource(sourceUnit)
    setChoice(undefined)
    setUnreviewed(!next)
    if (next) preview(next, sourceUnit)
  }

  const failure = localError || (unreviewed || pending ? undefined : error)
  const review = !pending && !unreviewed && !composing && !failure && feed.paste?.sourceUnit === source
    ? feed.paste : undefined
  const selected = review?.rows.length === 1 ? 0 : choice && choice.id === review?.previewId ? choice.index : undefined
  const status = pending ? '正在处理…' : failure || reviewMessage(review, selected, !!text)
  return createPortal(<Modal className="composition-paste" titleId="paste-title" cancel={() => !pending && cancel()}>
    <div className="paste-heading">
      <h2 id="paste-title"><Icon name="table" />粘贴进料组成</h2>
      <span>{streamTag} · 从 {names.get(anchor) || anchor} 开始</span>
    </div>
    <div className="paste-source">
      <textarea ref={input} id="paste-input" aria-label="粘贴来源数据" aria-describedby="paste-status"
        rows={2} spellCheck={false} autoComplete="off" value={text} readOnly={pending}
        placeholder="在这里粘贴表格数据，再次粘贴会替换整份预览"
        onCompositionStart={() => setComposing(true)} onCompositionEnd={() => setComposing(false)}
        onChange={e => edit(e.currentTarget.value)}
        onPaste={e => {
          e.preventDefault()
          if (pending || composing) return
          const plain = e.clipboardData.getData('text/plain')
          if (plain) request(plain, source)
          else setLocalError('剪贴板里没有纯文本，请复制数值后再试。')
        }} />
      <label>来源单位<select id="paste-source-unit" value={source} disabled={pending || composing}
        onChange={e => request(text, e.currentTarget.value)}>
        {units.map(symbol => <option key={symbol}>{symbol}</option>)}
      </select></label>
      <span>草稿单位 <b>{unit}</b></span>
      <button id="paste-check" disabled={pending || composing || !text} onClick={() => request(text, source)}>
        <Icon name="refresh" />重新预览
      </button>
    </div>
    {review && <PasteTable key={review.previewId} feed={feed} names={names} review={review} selected={selected}
      choose={index => setChoice({ id: review.previewId, index })} />}
    <div className="paste-footer">
      <div id="paste-status" role="status" className={failure || (review && !review.valid) ? 'paste-error' : undefined}>
        {status}
        {review && !review.valid && <button onClick={() =>
          document.querySelector('#paste-preview [aria-invalid=true]')?.scrollIntoView({ block: 'center' })}>
          定位首处错误
        </button>}
      </div>
      <button id="paste-cancel" disabled={pending} onClick={cancel}>取消</button>
      <button id="paste-accept" className="primary" disabled={!review?.valid || selected === undefined}
        onClick={() => review?.valid && selected !== undefined && accept(review.previewId, selected)}>
        <Icon name="check" />填入组成草稿
      </button>
    </div>
  </Modal>, document.body)
}
