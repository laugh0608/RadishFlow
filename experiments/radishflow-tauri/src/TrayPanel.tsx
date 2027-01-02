import { ObjectFinder, type FinderProps } from './ObjectFinder'
import { workbenchStatus } from './workbenchStatus'
import type { Tray } from './workbenchLayout'
import { Icon } from './Icon'
import { PackagePanel, type PackageDraft } from './PackagePanel'
import { ModelPreflight } from './ModelPreflight'
import type { CheckIssue } from './preflightProtocol'

type Props = FinderProps & PackageDraft & {
  showFeed: (unitId: string) => void
  locateIssue: (item: CheckIssue) => void
  tray: Tray
  pending?: boolean
  close: () => void
}

export function TrayPanel(props: Props) {
  const { tray, snapshot, pending, showTable, showPackage, close } = props
  const { controls: c } = snapshot
  const authoring = snapshot.library?.active?.authoring
  const { status } = workbenchStatus(snapshot)
  return <aside className="panel tray" id="tray" data-obstacle="left" aria-label={
    { package: '物性方法', tree: '工程浏览器', assist: '建模助手', help: '使用帮助', preflight: '计算预检' }[tray]}>
    <button className="bare dismiss" onClick={close} aria-label="关闭面板"><Icon name="x" /></button>
    <div className="tray-body">
      {tray === 'package' && <PackagePanel snapshot={snapshot} pending={pending} selection={props.selection} setSelection={props.setSelection}
        locate={props.locate} showFeed={props.showFeed} />}
      {tray === 'tree' && <ObjectFinder {...props} />}
      {tray === 'preflight' && <ModelPreflight {...props} />}
      {tray === 'assist' && <>
        <h2><Icon name="spark" />建模助手 <span className="badge ready">本地提示</span></h2>
        <section>
          <h3>当前工作台</h3>
          <p>{status}</p>
          {snapshot.issue && <p>{snapshot.issue.message}</p>}
          {c.pendingDrafts > 0 && <p>有 {c.pendingDrafts} 项草稿。保存副本只写入已应用的规格。</p>}
          {(!authoring || c.basis) && <button onClick={showPackage}>核对物性包</button>}
          {snapshot.result && <button onClick={showTable}>查看已应用规格的结果</button>}
        </section>
      </>}
      {tray === 'help' && <>
        <h2><Icon name="help" />使用帮助</h2>
        <section>
          {authoring ? <>
            <h3>建模案例</h3>
            <p>点击「添加设备」，也可以右击或双击画布空白处。选择类型后单击或按回车放置，Esc 取消。</p>
            <p>单击选中设备，双击或按回车打开属性卡。拖动或用方向键调整位置。⌘ S 保存工程、位置和手动视口。移动不进入工程撤销历史，也不触发计算。</p>
            <p>点击出口或按 L 连接物流，选择目标入口或外送。单击流股可编辑连接。先预览影响，再确认修改。</p>
            <p>断开和删除设备都保留流股。要移除流股，请单独删除。</p>
            <p>点击 PR76 预览内置合成包，选择组分。双击已连接的进料设备，填写温压、流量与组成。可从表格粘贴，换源后请复核。</p>
            <p>加热器可指定热负荷或出口温度。加热器与阀门的出口压力留空时沿用入口压力。闪蒸罐请选择绝热定压或定温定压。</p>
            <p>每台设备单独应用规格。仅修改已指定的热负荷时，也可按回车应用。Esc 还原当前输入，放弃草稿可还原整组。</p>
            <p>新建工程默认自动计算。左下角「预检」列出缺项和冲突，点击问题可定位。计算只接受完整四组分，各股进料的零值也要显式填写。</p>
            <p>右上角可暂停自动计算或取消任务。计算中可继续编辑和应用规格，结果只对应已应用的输入。取消、暂停或修复冲突与计算失败后，请手动恢复自动计算。</p>
            <p>首次保存物性包或另存为新版本时，请按提示确认清单升级。普通保存只更新工作副本。</p>
            <p>在工程菜单打开版本历史，比较已应用的输入并从指定版本继续。切换时可保留上次保存与当前编辑。重开或切换后请重新确认物性包，查看预检后再恢复计算。</p>
          </> : <>
            <h3>四组分闪蒸</h3>
            <p>在左下角 PR76 选择内置合成包，核对进料引用的四个组分后确认。单击选择，双击或按回车开卡。点 E-101 负荷标记可直接编辑。</p>
            <p>{snapshot.library?.active ? '在左上角工程菜单保存工作副本、另存为新版本或关闭案例。打开版本历史可比较输入、从指定版本继续工作。'
              : '在左上角工程菜单保存或打开副本。'}查阅已保存副本时，确认物性包后再恢复自动计算。</p>
          </>}
          <h3>双股对照</h3>
          <p>在流股表选择「双股对照」。可换股或交换两侧，差值为对比股减基准股。回图后按 R 返回对照。新结果不会恢复旧选择。</p>
          <h3>快捷键</h3>
          <dl>
            <dt>选择 / 平移</dt><dd>V / H</dd>
            <dt>临时平移</dt><dd>按住空格拖动</dd>
            <dt>缩放 / 适配全图</dt><dd>+ − / 0</dd>
            {authoring && <>
              <dt>连接物流</dt><dd>L 或点击端口</dd>
              <dt>删除当前图元</dt><dd>Delete</dd>
              <dt>重做</dt><dd>⇧ ⌘ Z</dd>
              <dt>画布内添加设备</dt><dd>Shift + F10</dd>
              <dt>微移 1 / 10</dt><dd>方向键 / Shift + 方向键</dd>
            </>}
            <dt>专注模式</dt><dd>F</dd>
            <dt>工程浏览器 / 流股表</dt><dd>B / R</dd>
            <dt>表内移动 / 翻页</dt><dd>方向键 / Page Up、Page Down</dd>
            <dt>行首 / 行尾</dt><dd>Home / End</dd>
            <dt>回图 / 返回原格</dt><dd>Enter / R</dd>
            <dt>查找对象或命令</dt><dd>⌘ K</dd>
            <dt>撤销已应用的修改</dt><dd>⌘ Z</dd>
            <dt>保存已应用的修改</dt><dd>⌘ S</dd>
            <dt>关闭当前层</dt><dd>Esc</dd>
          </dl>
        </section>
      </>}
    </div>
  </aside>
}
