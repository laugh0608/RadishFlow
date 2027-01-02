import { useLayoutEffect, useRef, useState } from 'react'
import { current, send } from './connection'
import { Modal } from './Modal'
import type { Snapshot } from './protocol'
import { allowsHeater, observation, outlet, type Evidence, type HeaterStep, type HeaterView } from './heaterDesign'
import './heaterTask.css'

export function HeaterEntry({ snapshot, unitId, fromResult = false }: {
  snapshot: Snapshot, unitId: string, fromResult?: boolean
}) {
  const u = snapshot.graph?.units.find(row => row.id === unitId)
  if (!snapshot.library?.active?.authoring || !u || u.kind !== 'heater') return null
  const source = fromResult && observation(snapshot, u)
  if (fromResult && !source) return null
  const reading = source && snapshot.result ? { resultId: snapshot.result.resultId, streamId: source.id } : null
  const op = { kind: 'open', unitId, reading } as const
  const state = current()
  const c = snapshot.controls
  const reason = !outlet(u) ? '请先连接物料出口' : u.heatDutyW == null ? '请先应用热负荷规格' :
    c.reviewingSaved ? '请先重绑并恢复自动计算' : c.pendingDrafts ? '请先处理规格草稿' :
    state.pending || state.queuedView || !allowsHeater(snapshot, op) ? '请等待当前操作完成' : ''
  return <button type="button" className="heater-entry" id={fromResult ? 'heater-from-result' : 'heater-design'}
    title={reason || '按出口温度反求本设备的热负荷'} disabled={!!reason}
    onClick={() => send({ command: 'heater_design', payload: op })}>
    {fromResult ? '从出口读数反求负荷' : '按出口温度反求负荷'}<span aria-hidden="true">↗</span>
  </button>
}

const titles = {
  draft: '设定出口目标', ready: '预检通过', trial: '隔离试算中', candidate: '试算完成',
  preview: '确认负荷变更', adopted: '已采纳负荷', forward: '正式复算中', reviewed: '正式复算完成', blocked: '任务已停止',
}

function value(n: number) {
  return Number(n.toPrecision(10)).toString()
}

function Balance({ evidence: e }: { evidence: Evidence }) {
  return <details className="heater-balance">
    <summary>收支复核通过 · 查看最大残差</summary>
    <dl>
      <dt>逐组分物料</dt><dd>{e.componentMolS.toExponential(3)} mol/s</dd>
      <dt>能量</dt><dd>{e.energyW.toExponential(3)} W</dd>
      <dt>缩放能量</dt><dd>{e.scaled.toExponential(3)}</dd>
    </dl>
  </details>
}

function Report({ task: d }: { task: HeaterView }) {
  const { check: c, trial: t, forward: f, stage } = d
  if (!c || stage === 'blocked') return null
  const adopted = stage === 'adopted' || stage === 'forward' || stage === 'reviewed'
  const e = f ? f.evidence : !adopted && t?.evidence
  return <>
    <div className="heater-metrics">
      <div><small>目标温度</small><strong>{value(c.targetK)} K</strong></div>
      <div><small>{f ? '正式出口' : '试算出口'}</small><strong>{e ? value(e.actualK) + ' K' : '—'}</strong></div>
      <div><small>实际值 − 目标</small><strong>{e ? e.residualK.toExponential(3) + ' K' : '—'}</strong></div>
    </div>
    {f && <p id="heater-verdict" data-met={f.met ?? 'unknown'} role="status">
      {f.met == null ? '已收敛 · 目标待核对' : f.met ? '已收敛 · 达到原目标' : '已收敛 · 未达到原目标'}
      <span>绝对温差上限 0.0001 K</span>
    </p>}
    <dl className="heater-values">
      <dt>{adopted ? '采纳前负荷' : '正式负荷'}</dt><dd>{c.beforeW} W</dd>
      {t && <><dt>{adopted ? '已采纳负荷' : '候选负荷'}</dt><dd className="heater-watts">{t.dutyW} W</dd>
        <dt>负荷变化</dt><dd>{t.dutyW > c.beforeW ? '+' : ''}{t.dutyW - c.beforeW} W</dd></>}
      <dt>允许范围</dt><dd>{c.lowerW} 至 {c.upperW} W</dd>
      {t && !adopted && <><dt>下限 / 上限余量</dt>
        <dd>{value(t.dutyW - c.lowerW)} / {value(c.upperW - t.dutyW)} W</dd></>}
      <dt>出口绝压</dt><dd>{c.outletPressurePa == null ? '沿用入口压力' : c.outletPressurePa + ' Pa'}</dd>
    </dl>
    {e && <Balance evidence={e} />}
    {t && <small className="heater-source" title={t.fingerprint}>{t.method} · 包指纹 {t.fingerprint.slice(0, 16)}…</small>}
    {stage === 'ready' && <p>试算将暂停自动计算。先定温求负荷，再用该负荷复核全流程。</p>}
    {stage === 'candidate' && <p>候选仅供审阅，正式工况未变。预览前将重新检查物性文件。</p>}
    {stage === 'preview' && t && <p className="heater-confirm">{c.beforeW === t.dutyW
      ? '负荷相同，只消费本次候选。保留原结果和撤销历史。'
      : '只修改这台加热器的计划负荷。原结果将失效，可一次撤销。'}采纳后不自动保存或复算。</p>}
    {stage === 'adopted' && <p>自动计算保持暂停。请按已采纳负荷重新求解，再核对原目标。</p>}
    {stage === 'reviewed' && <p>已核对本次正式运行。关闭后可在计算状态中恢复自动计算。</p>}
  </>
}

type Props = { snapshot: Snapshot, task: HeaterView, pending: boolean, error?: string }

export function HeaterTask({ snapshot: s, task: d, pending, error }: Props) {
  const [fields, setFields] = useState(d.fields)
  const [composing, setComposing] = useState(false)
  const { stage, actionId } = d
  const c = s.controls
  const unit = s.graph?.units.find(u => u.id === d.unitId)
  const stream = s.graph?.streams.find(row => row.id === d.streamId)
  const running = stage === 'trial' || stage === 'forward'
  const previous = useRef<string | null>(null)
  const step = (step: HeaterStep) => send({ command: 'heater_design', payload: { kind: 'step', step, actionId } })
  function cancel() {
    if (pending || composing) return
    if (running) {
      if (c.runId) send({ command: 'cancel_run', payload: { runId: c.runId } })
    } else step(stage === 'preview' ? 'dismiss' : 'close')
  }
  useLayoutEffect(() => {
    if (pending || previous.current === actionId) return
    const focus = { draft: 'target', ready: 'trial', trial: 'cancel', candidate: 'preview',
      preview: 'dismiss', adopted: 'forward', forward: 'cancel', reviewed: 'close', blocked: 'close' }[stage]
    document.getElementById('heater-' + focus)?.focus()
    previous.current = actionId
  }, [actionId, pending, stage])
  function action(name: HeaterStep, label: string, primary = false) {
    return <button type="button" id={'heater-' + name} className={primary ? 'primary' : undefined}
      disabled={pending || composing} onClick={() => step(name)}>{label}</button>
  }
  return <Modal id="heater-task" titleId="heater-title" cancel={cancel}>
    <div className="heater-head">
      <div><small>设计规格　/　加热器反算</small><h2 id="heater-title">{titles[stage]}</h2></div>
      <span>{unit?.tag}　→　{stream?.tag}</span>
    </div>
    <div className="heater-body">
      {stage === 'draft' && <>
        {d.observedK !== null && <p id="heater-observed" data-temperature-k={d.observedK}>
          正式出口读数　<b>{value(d.observedK)} K</b>　请另填目标。</p>}
        <p>给定出口温度，反求这台加热器的热负荷。允许负荷为零或负值。</p>
        <form id="heater-form" onSubmit={e => {
          e.preventDefault()
          if (!pending && !composing) send({ command: 'heater_design', payload: { kind: 'check', actionId, fields } })
        }}>
          {(['target', 'lower', 'upper'] as const).map(key => <label key={key}>
            {key === 'target' ? '目标出口温度' : key === 'lower' ? '负荷下限' : '负荷上限'}
            <span className="heater-input">
              <input id={'heater-' + key} type="text" autoComplete="off" spellCheck={false} maxLength={240}
                value={fields[key]} readOnly={pending} required aria-describedby="heater-units"
                onCompositionStart={() => setComposing(true)} onCompositionEnd={() => setComposing(false)}
                onKeyDown={e => { if (e.key === 'Enter' && (e.nativeEvent.isComposing || e.keyCode === 229)) e.preventDefault() }}
                onChange={e => setFields({ ...fields, [key]: e.target.value })} />
              <small>{key === 'target' ? 'K' : 'W'}</small>
            </span>
          </label>)}
        </form>
        <small id="heater-units">未写单位时按 K、W 读取。可直接输入 357 K 或 50 kW 等带单位的数值。</small>
      </>}
      <Report task={d} />
      {running && <p role="status">{c.phase === 'draining' ? '已撤销接收资格，正在回收后台任务…' :
        c.phase === 'verifying' ? '正在复核物性包与正式结果…' : '正在计算，自动计算已暂停…'}</p>}
      {(d.message || error) && <p role="alert">{d.message || error}</p>}
    </div>
    <div className="heater-actions">
      {!running && stage !== 'preview' && action('close', '关闭')}
      {running && <button id="heater-cancel" disabled={pending || !c.runId} onClick={cancel}>
        {c.phase === 'draining' ? '正在回收…' : stage === 'trial' ? '取消试算' : '取消复算'}</button>}
      {stage === 'draft' && <button id="heater-check" type="submit" form="heater-form"
        className="primary" disabled={pending || composing}>检查工况</button>}
      {(stage === 'ready' || stage === 'candidate') && action('edit', '修改目标与范围')}
      {stage === 'ready' && action('trial', '开始试算', true)}
      {stage === 'candidate' && action('preview', '预览差异', true)}
      {stage === 'preview' && <>{action('dismiss', '取消')}{action('adopt', '确认采纳', true)}</>}
      {stage === 'adopted' && action('forward', '正式复算', true)}
    </div>
  </Modal>
}
