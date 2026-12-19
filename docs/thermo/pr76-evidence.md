# PR76 轻烃参数与实验依据

更新时间：2026-12-19

本表追踪[首个真实物性包](mvp-model.md#首个真实物性包的证据要求)的候选来源、缺口和复核顺序。按[资料使用规则](../development/private-research-resources.md)分别审查技术适用性与使用许可。尚未冻结产品参数、拟合数据、独立留出或精度阈值。[C2-A](../../tests/thermo-validation/c2a-pr76/README.md)仍只覆盖丙烷和正丁烷的独立密度试验，原判定与门槛不变。

## 纯物质参数

复用 [C2-A 记录的环境](../../tests/thermo-validation/c2a-pr76/environment.json)，核对 CoolProp 8.0.0 的完整 Git 版本。按 CAS 区分组分，特别是正丁烷和异丁烷。用 `AbstractState("PR", name)` 读取临界温度、临界压力、偏心因子、摩尔质量和气体常数。丙烷、正丁烷与[已存参数](../../tests/thermo-validation/c2a-pr76/parameters.json)一致。甲烷和乙烷仍属候选。

| 组分与 NIST WebBook 相变表 | PR 的 Tc、Pc 与表中 AVG 所列范围对照 | 偏心因子复算绝对差 |
| --- | --- | ---: |
| [甲烷](https://webbook.nist.gov/cgi/cbook.cgi?ID=C74828&Mask=4) | 均在范围内 | 1.69 × 10⁻⁶ |
| [乙烷](https://webbook.nist.gov/cgi/cbook.cgi?ID=C74840&Mask=4) | 均在范围内 | 5.11 × 10⁻⁴ |
| [丙烷](https://webbook.nist.gov/cgi/cbook.cgi?ID=C74986&Mask=4) | 均在范围内 | 4.79 × 10⁻⁵ |
| [正丁烷](https://webbook.nist.gov/cgi/cbook.cgi?ID=C106978&Mask=4) | 均在范围内 | 1.50 × 10⁻¹³ |

临界温度按 K 比较，压力从 bar 换成 Pa。AVG 的 ± 范围只用于发现异常，不能直接作为模型误差限。按[偏心因子定义式 1](https://tsapps.nist.gov/publication/get_pdf.cfm?pub_id=956540#page=3)，取 PR 的 Tc、Pc 和同版本 HEOS 在 `T = 0.7 Tc`、汽相质量分数为零时的饱和压力，计算 `−log10(psat / Pc) − 1`。这是同库交叉检查。冻结前还须逐项核对独立蒸气压资料、临界常数取值、有效位和不确定度。摩尔质量须统一原子量基准、精度与 kg/mol 换算，记录气体常数的来源和单位。

### 乙烷复核

乙烷的目标温度约为 213.73 K。[NIST WebBook 乙烷表](https://webbook.nist.gov/cgi/cbook.cgi?ID=C74840&Mask=4#Thermo-Phase)给出的两段 Antoine 关联式最高只到 199.91 K，不能直接用于该点。改查 [Straty 与 Tsumura 的表 2](https://pmc.ncbi.nlm.nih.gov/articles/PMC5291311/)。按原表标称温度逐行比较，压力由 kPa 换算到 Pa，不合并重复观测。以实验压力为分母，HEOS 饱和压力在 210 K 的四行低约 0.055% 至 0.112%，在 215 K 的一行低约 0.033%。

[原文第 35 页](https://nvlpubs.nist.gov/nistpubs/jres/80A/jresv80An1p35_A1b.pdf#page=1)采用 IPTS-68。此压段的 0.01% 指校准用空气活塞压力计的准确度，不能作为整项蒸气压测量的不确定度。[后续汇编表 1 第 17 页](https://www.govinfo.gov/content/pkg/GOVPUB-C13-746c73cca09dfa6ec0c4cca3b3e98ca0/pdf/GOVPUB-C13-746c73cca09dfa6ec0c4cca3b3e98ca0.pdf#page=23)也明确列出这批观测，不能重复计为独立实验。

固定 PR 的 Tc = 305.322 K、Pc = 4,872,200 Pa，按同一标称温度 213.7254 K 比较，暂未换算温标。按[原文式 1 与系数](https://nvlpubs.nist.gov/nistpubs/jres/80A/jresv80An1p35_A1b.pdf#page=4)计算时，式内的约化变量仍用原文三相点和临界温度，三次项系数为负。先回算 210 K 和 215 K，分别得到约 333.969 和 407.407 kPa。原文注 12 说明系数可能继续修订。

| 目标点的饱和压力来源 | 估算压力 / Pa | 复算偏心因子减去 PR 候选值 0.099 |
| --- | ---: | ---: |
| Straty 与 Tsumura 式 1 | 387,641 | +0.0002954 |
| CoolProp 8.0.0 HEOS | 387,449 | +0.0005108 |

只切换饱和压力来源，复算值相差约 0.0002154。两项均为估算，原表没有目标温度的直接观测。仍须核查 HEOS 所列 `Buecker-JPCRD-2006` 采用了哪些原始实验、温标换算、测量不确定度及 PR 候选值的出处和舍入规则。保留乙烷原候选值。

## 二元参数与汽液平衡

[CoolProp 立方型方程说明](https://coolprop.org/coolprop/Cubics.html#interaction-parameters)明确未附带二元交互参数。六对均须单独审阅 PR76 版本、混合规则、温区和 `kij` 来源。缺参不得静默补零。用于对照的 `kij = 0` 应显式登记为对称假设，不直接套用 HEOS 参数。参数选择规则见[正反例](mvp-model.md#pr76-参数校验样例规划)。

复核 [ThermoML](https://trc.nist.gov/ThermoML/) 归档校验和后流式筛查 11,923 个 JSON。下表计数只表示归档中可配对的候选点。零表示本次范围内未筛到，文献线索没有计入点数。

| 组分对 | 候选点 | DOI 数 | 来源与缺口 |
| --- | ---: | ---: | --- |
| 甲烷 / 乙烷 | 94 | 3 | [17 点](https://trc.nist.gov/ThermoML/10.1021/acs.jced.5b00610.html)、[60 点](https://doi.org/10.1021/je300843n)、[17 点](https://doi.org/10.1021/je700210n)。见[分组核查](#甲烷与乙烷的留出资格) |
| 甲烷 / 丙烷 | 23 | 1 | 与第一行首篇同源，另找独立来源 |
| 甲烷 / 正丁烷 | 18 | 1 | 与第一行首篇同源，另找独立来源 |
| 乙烷 / 丙烷 | 0 | 0 | [1970 年低温实验](https://pubs.acs.org/doi/10.1021/je60044a020)与 [1988 年低温实验](https://pubs.acs.org/doi/abs/10.1021/je00052a015)分开追溯。见[实验与拟合溯源](#乙烷与丙烷的实验与拟合溯源) |
| 乙烷 / 正丁烷 | 0 | 0 | [Lhoták 与 Wichterle](https://www.sciencedirect.com/science/article/abs/pii/0378381281850066)用静态池测量 303.15–363.40 K 的四条等温线，文中参数用于 RKS。原始观测待查 |
| 丙烷 / 正丁烷 | 86 | 2 | [16 点](https://doi.org/10.1021/je0496701)、[70 点](https://doi.org/10.1021/je800377b)。见[分组核查](#丙烷与正丁烷的留出资格) |

### 二元参数的来源与适用性

[Fateen 等，2013，式 12、表 1 与表下注](https://pmc.ncbi.nlm.nih.gov/articles/PMC4195455/pdf/#page=4)采用 PR 和经典 van der Waals 混合规则。表中有两类参数，须分开查证。

- 第 20、22、35、41、45 行覆盖乙烷 / 正丁烷、乙烷 / 丙烷、甲烷 / 乙烷、甲烷 / 正丁烷和甲烷 / 丙烷。五行对照用的常数 `k12` 均未标注缺参后另拟合的脚注，按原文来自 Aspen Plus 数据库。文献公开列出对照结果，仍缺原始拟合记录、可用温区与参数使用许可。未采用这些数值。表中丙烷 / 异丁烷不能替代丙烷 / 正丁烷。
- 作者拟合的三个系数用于随温压变化的对称交互参数，不能逐项填入常数栏。原文引用 1976 年 PR 方程，仍须复核纯物质常数、温度函数及实现版本。若后续评估这条关联式，须独立审查模型变更及拟合范围。

[同文参考文献 27、28、37](https://pmc.ncbi.nlm.nih.gov/articles/PMC4195455/pdf/#page=9)分别指向上述乙烷 / 正丁烷高压实验、1988 年乙烷 / 丙烷低温实验和 [1972 年甲烷 / 乙烷实验](https://pubs.acs.org/doi/10.1021/je60052a022)。三批均须排查与拟合数据的重叠。仅凭参考文献表无法推断哪些行参加了拟合，也无法推断商业常数所用的原始数据。

[Guo 学位论文式 2.6、2.7 及第 6.3.2 节](https://research-repository.uwa.edu.au/files/9835000/Guo_Jerry_Yuning_2015.pdf)给出经典混合规则，并说明计算沿用 HYSYS 的 PR 默认交互参数。另行调整的是临界区交叉模型的参数。这里能追溯模型选择，不能据此把第 5 章实验登记为一套独立拟合的 PR76 常数。

### 甲烷与乙烷的留出资格

按下方[复核步骤](#复核步骤)重读三篇 ThermoML 记录。表中编号是每篇内部的 `nPureOrMixtureDataNumber`，依次为压力和汽相组成。温区仅统计已配对的候选点，液相组成 x 与汽相组成 y 均以甲烷为基准。

| 来源 | 组号与测法 | 温区 / K | 点数 | 需要保留的区别 |
| --- | --- | ---: | ---: | --- |
| [May 等，2015](https://trc.nist.gov/ThermoML/10.1021/acs.jced.5b00610.html) | 1 静态密闭池，2 色谱 | 203.22–243.61 | 17 | 同文还有其他轻烃对，划分时按来源整组处理 |
| [Han 等，2012](https://trc.nist.gov/ThermoML/10.1021/je300843n.html) | 2 循环釜，3 色谱 | 126.01–140.01 | 60 | 另有 8 个端点，y 缺正的扩展不确定度。原文的 MHV1 与 Wilson 参数不能直接当作 PR76 的 `kij` |
| [Janisch 等，2007](https://trc.nist.gov/ThermoML/10.1021/je700210n.html) | 10 静态密闭池，12 色谱 | 149.96–270.038 | 17 | 另有 11 个键在组 9 与 10 的压力相等，暂不与组 12 配对。组 10 和 12 的温度分属液相和汽相，须查原表确认对应观测 |

三篇署名无重合，候选点没有完全相同的标称温度。压力和 y 的合成不确定度由数据编制者按标准不确定度传播评定，置信水平标为 95%，相关组未列覆盖因子。不能直接按 2 折算标准不确定度，也不能仅凭署名和 DOI 认定实验独立。

**温区相交只能初筛。** Han 的温区与另外两批分离。Janisch 有 6 点落在 May 的温区内。进一步对每组的十进制 `(T, x)` 坐标取二维凸包，含边界检查另一组的候选点。May 的凸包只覆盖 Janisch 的 2 点，反向覆盖 11 点，两次均无边界点。该检查只判断几何覆盖，不能证明压力覆盖、相态适用性或插值精度。下一步优先核对两篇原表、装置和样品来源，分开报告范围内对照和外推。三批均未指定为拟合或独立留出。

### 原始观测与重复收录

- **May 组与学位论文同源。** [Guo 的学位论文第 5.1.1 节及表 5.1、5.2](https://research-repository.uwa.edu.au/files/9835000/Guo_Jerry_Yuning_2015.pdf#page=76)列出 5 个等容点和 12 个等温点。以十进制温度和液相甲烷摩尔分数做键，逐行与 [May 组 1、2](https://trc.nist.gov/ThermoML/10.1021/acs.jced.5b00610.html)交叉核对。17 个键及汽相乙烷摩尔分数全部相同，压力差的绝对值均不超过 0.5 kPa。论文压力列保留一位小数，归档为整数 kPa。该差值只用来识别同源数据。论文明确指出等容与等温实验交接处存在重复测量，两行须同组处理。保留 17 行供追溯，不增加独立样本数。论文引用 Janisch 作为对照，尚不能据此认定两批实验共用装置。
- **Janisch 组的压力冲突集中于不确定度。** [组 9 和密度组 11、组 10 和汽相组 12](https://trc.nist.gov/ThermoML/10.1021/je700210n.html)分别有完全相同的 15 和 28 个温度、液相组成键。组 9 与 10 的 11 个共有键压力均相同，其中 8 个键的合成扩展不确定度不同。不能按压力相等任取一组，也不选择较小的不确定度。原表确认配对前维持排除，94 点总数不变。
- **压力单项候选另计。** [Baidakov 等的表面张力研究](https://www.sciencedirect.com/science/article/abs/pii/S0378381213003476)以毛细上升实验为主。[ThermoML 归档](https://data.nist.gov/od/id/mds2-2422)中 DOI `10.1016/j.fluid.2013.07.008` 的组 2 有 73 个唯一温度与液相组成键，扣除 12 个端点后有 61 个正压且带正扩展不确定度的内点，覆盖 93.15–283.15 K。没有对应的汽相组成组，不纳入压力与 y 联合对照。现有公开摘要还不足以排除液相组成由压力或其他模型反推的可能，原始方法查清前不作为独立泡点压力基准。

### 乙烷与丙烷的实验与拟合溯源

- **1970 年表 I 是平滑结果。** [Djordjevich 与 Budenholzer，1970，第 10–12 页](https://pubs.acs.org/doi/10.1021/je60044a020)采用循环式与连续流式两套装置，以气相色谱分析组成。作者认为两套结果一致。[表 I 和结果讨论](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/11-20/je60044a020.pdf#page=2)明确列出平滑后的液、汽相乙烷摩尔百分数、绝对压力及计算的平衡常数。原测量与平滑值的偏差统计不能用作逐点测量不确定度。表 I 的压力列中途从 psia 改为 mmHg，−150、−200 与 −230 °F 三段要读后一个表头。组成需除以 100。不得把平滑行或由同一组成计算的平衡常数当作新增独立观测。
- **1970 年实验参与了已有拟合。** [Stryjek，1989，第 1423 页及文献 34](https://list.iupac.org/publications/pac/1989/pdf/6108x1419.pdf#page=5)在核算压力偏差时明确讨论 Djordjevich 与 Budenholzer 的观测。这批数据不能用于独立验证该文拟合结果。作者怀疑两套装置的测量间有系统偏差，须保留装置分组，不能据此剔点。[式 1–11 与表 1、2、4](https://list.iupac.org/publications/pac/1989/pdf/6108x1419.pdf#page=2)采用修正的纯物质温度函数，对压力相对误差平方和等权拟合，交互参数可随温度线性变化。即使斜率为零，仍不能直接用作当前 PR76 常数。6 篇文献、29 条等温线、294 点是整个组分对的合计。
- **1988 年实验与后续拟合的逐点关系待核。** [Fateen 等，表 1 第 22 行](https://pmc.ncbi.nlm.nih.gov/articles/PMC4195455/pdf/#page=4)汇总了 10 组、204 点。[文献 28](https://pmc.ncbi.nlm.nih.gov/articles/PMC4195455/pdf/#page=9)列出 Blanc 与 Setier 的实验。尚无法确认其中哪些观测进入温压关联式，也不能由此确定对照常数的拟合来源。
- **优先回查重叠温区。** [GERG TM15 表 A2.1](https://www.gerg.eu/wp-content/uploads/2019/10/TM15.pdf#page=407)列出 1970 年的 128–172 K、180–255 K 两组和 1988 年的 195–270 K 一组。195–255 K 的范围交集不能证明测点重复。汇编用于模型开发和评价，检索文本合并了总点数与采用点数两列，暂不据此计数或推断拟合归属。

[GERG TM15 表 A2.7 及脚注 a–c](https://www.gerg.eu/wp-content/uploads/2019/10/TM15.pdf)可单独核对体系合计。乙烷 / 丙烷行列出 494 个可用点，其中 286 个用于 GERG-2004 开发。此处液、汽相组成均以丙烷为基准，转成乙烷时分别取同相补数。汇总范围的 0.00 与 1.00 可以来自近纯组分，不能据此剔除原始行。两列合计无法反推某篇论文的训练行或 PR76 参数来源。

#### 低温实验与补充表逐行对照

[1970 年文献 1](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/11-20/je60044a020.pdf#page=3)指向 L. Djordjevich 1968 年在 Illinois Institute of Technology 的博士论文。[美国国家标准局的文献目录](https://www.govinfo.gov/content/pkg/GOVPUB-C13-9df9428a7347412457b9b3f4851e3dff/pdf/GOVPUB-C13-9df9428a7347412457b9b3f4851e3dff.pdf#page=129)给出可检索题名 *Phase equilibrium for ethane propane system at low temperatures*。尚未取得正文，未能按装置分组。

[Blanc 与 Setier，1988，正文和表 I–VII](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/31-39/je00052a015.pdf#page=1)报告 195–270 K 共七条等温线、152 个未平滑数据点。[摘要](https://pubs.acs.org/doi/abs/10.1021/je00052a015)列六个温度，另一个见[表 V，225 K](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/31-39/je00052a015.pdf#page=3)。装置采用闭路汽相循环，组成以气相色谱分析。文中 0.015 K 的温度精度和 5 MPa 时 0.5 kPa 的压力精度不能直接当作全表逐点不确定度。纯物质压力脚注、平衡常数及关联式计算结果不另计点。

[2020 年基准库表 4](https://pubs.acs.org/doi/10.1021/acs.iecr.0c01734)的[文献 116、119](https://www.researchgate.net/publication/343026762_Benchmark_Database_Containing_Binary-System-High-Quality-_Certified_Data_for_Cross-Comparing_Thermodynamic_Models_and_Assessing_Their_Accuracy)分别对应 1970 和 1988 年论文。[ACS 补充表](https://doi.org/10.1021/acs.iecr.0c01734.s001)工作表 `2_3` 的 A 列按区块列出处及 DOI，下一行 B 列是温度。数据列 A–C 依次为压力（bar）、液相和汽相乙烷摩尔分数。按来源 DOI 定位，不能按温度就近配对。以下原表行号按各等温线数据行从 1 起算，包含纯物质端点，不计表头与脚注。

| 论文与原表 | 温度 / K | 来源格 | 补充表数据行 | 原表文本对应关系 |
| --- | ---: | --- | --- | --- |
| 1970 表 I，−230 °F | 127.59 | A10 | 13–24 | 12 行组成对应第 2–13 行平滑值，压力另核 |
| 1988 表 V | 225 | A79 | 82–101 | 20 行对应第 1–20 行 |
| 1988 表 III | 245 | A123 | 126–151 | 26 行对应第 1–19、22–28 行 |
| 1988 表 II | 255.4 | A153 | 156–182 | 27 行对应第 1–22、25–29 行 |

- 1970 年这组两相组成均与平滑表一致。按 [NIST 常规 mmHg 换算](https://www.nist.gov/pml/special-publication-811/nist-guide-si-appendix-b-conversion-factors/nist-guide-si-appendix-b9)，原压力乘 0.001333224 得 bar。按补充表五位有效数字比较，6 行吻合，第 13、16、19、20、21、23 行有差异。差异与先将 mmHg 保留至两位小数再换算相容，尚未证实处理流程。保留差异，不回填原表。
- 1988 年将补充表压力除以 10 还原为 MPa，压力和两相组成均按原表四位小数对照，73 个三元组按原顺序匹配。三张表中有四行未在这些区块找到，原因待查。1970 年入选的 127.59 K 不在两篇论文重叠温区，不能用这些区块判定其余等温线有无重复。
- 本次对照基于论文可检索文本，版面列界仍须复验。[发布页](https://acs.figshare.com/articles/dataset/Benchmark_Database_Containing_Binary-System-High-Quality-Certified_Data_for_Cross-Comparing_Thermodynamic_Models_and_Assessing_Their_Accuracy/12774161)标注 CC BY-NC 4.0。此次只读核对未归档原件，也未批准参数提取、分发或商业派生。重复收录不增加独立实验数，乙烷 / 丙烷联合候选保持为 0。

#### 低温表内的平衡常数复核

沿用上表的行号，仅用原论文可检索文本交叉检查列序。把液相、汽相乙烷摩尔分数分别记为 x、y，计算乙烷的 `y/x` 和丙烷的 `(1−y)/(1−x)`，按各表显示位数比较。纯组分端点不参与。此检查不依赖压力，不能解释压力换算差异，也不构成独立的模型验证。

| 范围 | 复算结果 | 仍待核实 |
| --- | --- | --- |
| [1970 年表 I](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/11-20/je60044a020.pdf#page=2)的 −230 °F 段第 2–13 行 | 两位小数下 24 项中 23 项吻合。第 5 行丙烷复算约 0.05486，直接舍入得 0.05，检索文本为 0.06 | 对应补充表第 16 行，也是六处压力差之一。两相组成各允许末位半格（0.005 摩尔百分点），复算范围约 0.05480–0.05493，仍低于 0.055。核对扫描页、排版及中间舍入，不改原值 |
| [1988 年表 II 第 23–25 行、表 III 第 20–22 行](https://www.electronicsandbooks.com/edt/manual/Magazine/J/Journal%20of%20Chemical%20%26%20Engineering%20Data/31-39/je00052a015.pdf#page=2) | 每组含两行未收录和后一行已收录数据。四位小数下 12 项均吻合 | 未发现可由该比值解释的列错位，仍缺四处未收录的具体理由 |

[2020 年基准库正文与表 4](https://www.researchgate.net/publication/343026762_Benchmark_Database_Containing_Binary-System-High-Quality-_Certified_Data_for_Cross-Comparing_Thermodynamic_Models_and_Assessing_Their_Accuracy)将乙烷 / 丙烷列为非理想体系，未判明偏离理想性的原因。两组分均处于亚临界条件时，作者对这类汽液平衡数据要求通过点检验，并在积分、微分、无限稀释三项中至少再通过两项。未找到逐行筛选回执。文中按具体模型预测情况排除某点对评分的影响，不能据此解释补充表缺行。

[Illinois Tech 图书馆](https://guides.library.iit.edu/c.php?g=1154627&p=8447602)提供学位论文库与馆藏扫描申请途径。按已知题名和作者仍未查到 1968 年论文公开全文。未向馆方提交申请。

### 丙烷与正丁烷的留出资格

按[复核步骤](#复核步骤)重读两篇归档，以丙烷为组成基准。只取正丁烷，排除同文的异丁烷体系。两篇均报告循环法，具体装置与样品仍须回查。

| 来源 | 压力组与汽相组成组 | 配对后的温区 / K | 联合候选 | 排除项与方法限制 |
| --- | --- | ---: | ---: | --- |
| [Kayukawa 等，2005](https://trc.nist.gov/ThermoML/10.1021/je0496701.html) | 1、2 | 270–310 | 16 | 17 个压力键中有 1 个内点缺汽相组成。两组温度分别标为液相和汽相，须对照原表 |
| [Seong 等，2008](https://trc.nist.gov/ThermoML/10.1021/je800377b.html) | 3、4 | 273.15–323.15 | 70 | 82 对中排除 12 个纯组分端点。原文使用 PR 与 Wong–Sandler 混合规则，其拟合参数不适用于当前经典混合规则 |

两组没有相同标称温度。沿用甲烷 / 乙烷的十进制 `(T, x)` 凸包方法，Seong 的 70 点中有 46 点落在 Kayukawa 温区内，其中 22 点落入其凸包。反向有 12 点落在 Seong 温区内，均在其凸包内。两次均无边界点。若按来源整组留出，须将范围内对照和外推分开。86 点只作候选，不据此认定实验独立或调整 C2-A 密度判据。

### 复核步骤

1. 按 InChIKey 和文献内组分编号选出恰含目标二组分且列出液相和汽相的数据组。限单一测量量、无额外约束、自变量仅为温度和液相摩尔分数的组。按变量编号、相和组分读取数值。
2. 以表中首个组分为基准，仅在二元体系对另一组分的摩尔分数取补数。压力从 kPa 换算为 Pa。同一 DOI 内按十进制温度和液相组成精确配对，压力与汽相组成各须唯一，且均有正的合成扩展不确定度字段。
3. 保留温压为正、两相组成均在开区间 (0, 1) 内且互异的点。端点、多重匹配和缺项另查，不按行号或最近邻配对。甲烷 / 乙烷复现[上次初筛](../devlogs/2026-12/2026-W51.md#2026-12-16-轻烃物性证据初筛)的 94 点，另有 11 条多重匹配和 8 条边界记录。
4. 回查原表与归档组号的对应关系、实验装置、覆盖因子和重复发表关系。跨组分对按 DOI 及原始实验来源整体分组，预先划定拟合、留出、温压组成范围和误差限。同一篇中的不同组分对不能充当独立留出。
5. 先以显式零假设做对照。给定温度和液相组成时，比较泡点压力与汽相组成。做 TP 闪蒸须另有总组成，不能把输入压力当预测量。分别核对相态、逸度和逐组分闭合。只有在来源、许可与独立验证均满足时，才考虑冻结参数或调整假设。密度、焓和 PH 按各自的证据要求另验。

## 接下来的事项

与应用层迁移并行，继续核实[乙烷 / 丙烷](#低温实验与补充表逐行对照)。乙烷偏心因子差异与甲烷 / 乙烷留出资格仍分别跟踪。

- [x] 定位 1968 年论文题名，核对 1988 年等温线、2020 年补充表的两篇来源及行号。
- [x] [表内平衡常数复核](#低温表内的平衡常数复核)已定位一项待核差异，1988 年四处缺行仍无筛选依据。
- [ ] 优先核对 1970 年第 11 页低温表头、第 5 行丙烷平衡常数和六处压力差。另查 1968 年两套装置的未平滑记录，以及 1988 年表 II、III 的四行筛选依据。
- [ ] 逐组核实测量不确定度、拟合或评价用途及复用许可。未确认独立性前不指定留出集，不修改参数或 C2-A 判定。
