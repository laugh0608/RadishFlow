---
maintenance: living
status: partial
statusNote: 已核偏心因子版本及两组原刊温度。113 行仍待核原表。尚未冻结参数、适用域或分发条件。
---

# D3 轻烃参数来源与使用范围核查

更新时间：2027-01-02

供维护 [PR76 首包](pr76-evidence.md#首版交付物与离线复算)和审阅工程依据的人员核对。当前证据支持本地比对，无法给出四组分混合物可公开交付的 EOS 温压窗口。下文区分软件中实际使用的数值、原始来源、使用条件和独立测量。处理越界的[运行规则](pr76-domain-review.md)已用合成包验证。

## 四个纯组分

在既有 [CoolProp 8.0.0 环境](../../tests/thermo-validation/c2a-pr76/environment.json)分别读取 PR 运行值、立方型 JSON 和 HEOS 主记录。按 CAS 和单位核对临界温度、临界压力、偏心因子及摩尔质量，四个组分共 16 项分别相符。立方型记录未列逐字段引文或温压声明。HEOS 的文献只能作为追查线索，不能把它的适用域移给 PR76。

按相同修订核对 [CoolProp 立方型表](https://github.com/CoolProp/CoolProp/blob/ae81610e7d23efc57f9d051c8e70a4d66e87537f/dev/cubics/all_cubic_fluids.json)与[装载代码](https://github.com/CoolProp/CoolProp/blob/ae81610e7d23efc57f9d051c8e70a4d66e87537f/src/Backends/Cubics/CubicsLibrary.cpp#L29-L39)，16 项与本机 PR 读数相符。表文件与 [2016 年的版本](https://github.com/CoolProp/CoolProp/commit/59399842316aa1954e9ea166bb6495df502eb7f6)字节一致。[生成脚本](https://github.com/CoolProp/CoolProp/blob/ae81610e7d23efc57f9d051c8e70a4d66e87537f/dev/cubics/generate_cubics_listing.py)曾通过未指定后端的 `PropsSI` 取值。用 8.0.0 重查该调用，四种临界压力均与静态表有差异，其中丙烷低约 34.67 Pa。复现实验应固定表和后端。

| 组分 | 本轮可判断 | 仍需证据 |
| --- | --- | --- |
| 甲烷 | 两代原子量与取位可分别复现两个质量值。原文临界压力有冲突 | 软件选值依据及质量基准 |
| 乙烷 | 同库 HEOS 蒸气压反推值与 PR 表的三位小数不符。历史关联式对温标敏感 | 原始实验选取、修订及偏心因子依据 |
| 丙烷 | [Lemmon 等表 1、2 与式 1–3](https://tsapps.nist.gov/publication/get_pdf.cfm?pub_id=832438#page=2)支持质量和临界量。临界压力取自最终方程在临界温度和密度下的计算 | 偏心因子、独立量热。热容与生成焓分查 |
| 正丁烷 | [转引表 6.18](https://www.sciencedirect.com/topics/earth-and-planetary-sciences/butane)支持质量和临界量。表 6.19 是异丁烷 | [原论文](https://doi.org/10.1063/1.1901687)原表、偏心因子与独立量热。既有液体密度结论不变 |

在 300–1000 K 共同低温段，把气相热容表达式乘以 `T²/R`，按原始十进制精确换算到 Bernstein 基。四个多项式各七个系数均为正，基函数非负且和为一，因此该段上拟合的 Cp 为正。此检查不评价实测精度、压力覆盖或混合物适用性。[本地焓基准](pr76-evidence.md#本地复核基准)不变。

### 甲烷的原子量与临界压力

[Setzmann 与 Wagner 第 1064 页](https://www.nist.gov/system/files/documents/srd/jpcrd425.pdf#page=4)的摩尔质量指向[文献 209](https://www.nist.gov/system/files/documents/srd/jpcrd425.pdf#page=56)。按 [IUPAC 1985 表 2](https://ciaaw.org/pubs/TSAW-1985.pdf#page=10)取 C、H，计算 C + 4H 后按 g/mol 就近取四位小数，可复现 PR 候选。[1995 年修订碳原子量](https://ciaaw.org/pubs/TSAW-1995.pdf#page=2)后，采用[更新的表](https://www.ciaaw.org/pubs/TSAW-1997.pdf#page=6)可复现 CEA 值。单靠最后一步舍入无法解释差异。

同一论文第 1064 页印为 4,592,200 Pa，[第 1092 页](https://www.nist.gov/system/files/documents/srd/jpcrd425.pdf#page=32)说明最终方程约束为 4,599,200 Pa。后者与候选一致。保留两处定位，避免把第一处印值直接录入参数。

### 乙烷的温标与舍入

沿用[标称温度对照](pr76-evidence.md#乙烷复核)。按[九州大学 PROPATH 手册](https://www.cc.kyushu-u.ac.jp/scp/system/library/PROPATH/manuals/p-propath/c2h6_bw.pdf#page=1)的温标，假设 `0.7 Tc` 所得 213.7254 K 按 ITS-90 表示。用 [BIPM 式 6 和表 3](https://www.bipm.org/documents/20126/41773843/Guide_ITS-90_1_Introduction_2018.pdf#page=17)换至 IPTS-68 得约 213.71453 K。代入 [Straty 与 Tsumura 式 1](https://nvlpubs.nist.gov/nistpubs/jres/80A/jresv80An1p35_A1b.pdf#page=4)并保留该式自身的三相点、临界点，估得饱和压力约 387476 Pa。用 PR 候选临界压力计算，偏心因子约 0.099481。

按指南在此温段列出的约 1.5 mK 双向扰动，重算范围约 0.099455–0.099506，跨过就近取三位小数的分界 0.0995。这只检验温标敏感性，未合并测量与拟合误差。[1998 年表 6](https://ogst.ifpenergiesnouvelles.fr/articles/ogst/pdf/1998/03/ruffier-meray_v53n3.pdf#page=5)已列出相同候选值，但临界量不同。未核实 [2006 年参考方程](https://doi.org/10.1063/1.1859286)对原始观测的取舍与换算，维持候选状态。

### 偏心因子的早期记录

按 `ω = −log10(Psat / Pc) − 1`，在 `0.7 Tc` 用同单位压力复算。软件历史能定位采用的数值，关联式复算能检查舍入是否相容，二者都不能独自确定字段的原始选值依据。

| 物种 | 候选 ω 与版本 | 交叉核对 |
| --- | --- | --- |
| 甲烷 | [0.01142](https://github.com/ibell/coolprop/blob/4e54ab663b343910a050aecc30994a470ba15307/CoolProp/purefluids/Alkanes.cpp#L38) | [式 3.2](https://www.nist.gov/system/files/documents/srd/jpcrd425.pdf#page=22)及[表 26](https://www.nist.gov/system/files/documents/srd/jpcrd425.pdf#page=26)得 0.01140628，舍入至候选末位仍有差异 |
| 乙烷 | [0.099](https://github.com/ibell/coolprop/blob/4e54ab663b343910a050aecc30994a470ba15307/CoolProp/purefluids/Alkanes.cpp#L357) | 见[温标与舍入](#乙烷的温标与舍入)，三位小数的出处待核 |
| 丙烷 | [0.1521](https://github.com/ibell/coolprop/blob/60cc9a3bc5f6932bf83c6ba357f7ee3099905372/CoolProp/purefluids/R290.cpp#L246) | [式 5](https://tsapps.nist.gov/publication/get_pdf.cfm?pub_id=832438#page=4)得 0.15213712，舍入到四位小数相符 |
| 正丁烷 | [2014 年从 0.099 改为 0.200810094644](https://github.com/ibell/coolprop/commit/1dacd0a6aff7edc7b8ceed1818d50cd6d94b7ddc) | [同版检查](https://github.com/ibell/coolprop/blob/1dacd0a6aff7edc7b8ceed1818d50cd6d94b7ddc/CoolProp/AllFluids.cpp#L360-L375)采用 1% 相对差，不能用作实验精度或首包放行条件 |

## 六个二元对

复核既有 [ThermoML 来源与配对](pr76-evidence.md#二元参数与汽液平衡)。按文章内组分 ID、样品编号和数据组核对，分别检查测量属性、组成基准和不确定度来源。以下点数仅计原筛选下的联合泡点。所有二元对仍用显式零假设作本地对照，没有核准交互系数。

| 二元对 | 原点数 | 对首包工况的限制 |
| --- | ---: | --- |
| 甲烷 / 乙烷 | 94 | 三个来源，均在共同低温段以下。按来源核对拟合与留出，不随机拆点 |
| 甲烷 / 丙烷 | 23 | 同一来源，低于共同低温段，与另两对共享文献 |
| 甲烷 / 正丁烷 | 18 | 同上。另有三个固定温度配对，仍未评分 |
| 乙烷 / 丙烷 | 0 | 本批中同组列出两者的记录均含非零甲烷。需另查二元原表，分开原始观测与平滑值 |
| 乙烷 / 正丁烷 | 0 | 本批中同文列名未发现同组测量。另查静态池原表，不能移用其他模型系数 |
| 丙烷 / 正丁烷 | 86 | 仅 41 点与共同低温段相交，最高 323.15 K。两来源的温度交集不能代表联合覆盖 |

对丙烷 / 正丁烷，两来源均限定在公共低温段后，按温度与液相组成可找到落在对方测点凸包内的点。加入实测压力后，两个方向都没有测点落入对方的三维凸包。该事实不能推出两个凸包互不相交。泡点压力是待预测的输出，不能据此挑选留出点、剔除失败或设定参数温压域。仍需[独立 TP、焓差和 PH 证据](pr76-evidence.md#温区交集与独立验证矩阵)。

### 两对实验汇编

[IUPAC SDS 9 第 111 页](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=130)对相关资料给出暂定评价。按实验值栏统计下列两组，组成均为乙烷在液、汽相的摩尔分数。印刷页码与 PDF 页码有偏移。

| 物系 | 汇编与原刊 | 候选及复查重点 |
| --- | --- | --- |
| 乙烷 / 丙烷 | [第 114–115 页](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=133)，[1975 年原刊](https://doi.org/10.1135/cccc19750365) | 303.15–369.15 K，六条等温线 70 行。五行显示 x = y，须查临界量和精度，不能直接作两相内点 |
| 乙烷 / 正丁烷 | [第 116 页](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=135)，[1981 年原刊](https://doi.org/10.1016/0378-3812(81)85006-6) | 303.15–363.40 K，四条等温线 43 行。须核压力末位和组成绝对误差，区分邻页异丁烷 |

两表的误差估计不能直接用于逐行 95% 扩展不确定度判定。[GERG TM15 表 A2.1](https://www.gerg.eu/wp-content/uploads/2019/10/TM15.pdf#page=407)按原作者与年份列出的总数和开发采用数分别为 102 / 78、43 / 36。与汇编的覆盖及组成基准不同，无法从差额指定独立留出。

113 行只登记来源与计数，待核原刊、平滑处理、拟合重用与[汇编使用条件](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=4)。保留原七组 221 点和另三点待评的口径。以上温区不能外推为 EOS 适用域。

### 原刊与汇编的温度核对

[1975 年原刊](https://doi.org/10.1135/cccc19750365)的[第 365 页预览](http://cccc.uochb.cas.cz/first_pages/19750365.jpg)列出 11 条等温线。按首页摄氏读数加 273.15，与 [SDS 9 第 114 页](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=133)及[续表](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=134)核对，未作温标修正。

- 全组成范围四条温度一致，对应汇编 60 行。近乙烷临界温度的五条未收入该表，不能由其他数据库的总数推算各条行数。
- 近丙烷临界区按温度排序，首页换算为 367.22、369.18 K，汇编标为 367.66、369.15 K，分别涉及 6 和 4 行。汇编减首页为 +0.44 和 −0.03 K。尚未证明逐点对应，不自行校正或合并。优先查原表、脚注与勘误。五个显示 x = y 的候选中有两个也在这 10 行内。
- 同卷[前篇仪器论文](https://doi.org/10.1135/cccc19750360)的[首页](http://cccc.uochb.cas.cz/first_pages/19750360.jpg)用纯物质饱和蒸气压检查装置，不能作为另一组二元观测。

[1981 年原刊摘要](https://www.sciencedirect.com/science/article/abs/pii/0378381281850066)与[汇编第 116 页](https://srdata.nist.gov/solubility/IUPAC/SDS-9/SDS-9.pdf#page=135)的四条温度一致。摘要中纯正丁烷的装置检验须与二元测量分开。两篇均未取得可逐行核对的完整原表，温度标签相符不能确认压力、组成、误差和拟合独立性。113 行保持未评分。

2027-01-02 查 [1975 年](https://api.crossref.org/works?filter=updates%3A10.1135%2Fcccc19750365&rows=10)和 [1981 年](https://api.crossref.org/works?filter=updates%3A10.1016%2F0378-3812%2881%2985006-6&rows=10)的 Crossref 反向更新记录，均未见关联。前者的期刊题名与摘要检索未定位对应勘误。后者所在期刊的[同期及后十年勘误检索](https://api.crossref.org/journals/0378-3812/works?filter=from-pub-date:1981-01-01,until-pub-date:1991-12-31&query.title=erratum%20corrigendum%20corrigenda&select=DOI,title,volume,page&rows=20)有 10 条通用题名，公开书目信息不足以判定归属。不能据此排除勘误。暂停重复搜索，待合法原表或勘误正文再按卷页、物系和表号核对。

## 使用条件

沿用[逐件复核要求](pr76-evidence.md#真实包逐项复核)与[已有来源记录](pr76-evidence.md#首包候选边界)。补查公开原文、上游修订、数据集登记与引用要求。

- **软件。** [CoolProp MIT 条款](https://github.com/CoolProp/CoolProp/blob/ae81610e7d23efc57f9d051c8e70a4d66e87537f/LICENSE)要求软件副本或实质部分保留版权与许可声明。逐字段核查原始数据依据，不能用软件署名代替。
- **热力学库。** 气相表与 [NASA CEA v3.3.4](https://github.com/nasa/cea/releases/tag/v3.3.4) 对应文件逐字节相同。[同版 NOTICE](https://github.com/nasa/cea/blob/v3.3.4/NOTICE.txt) 指向 [NASA TP-2002-211556](https://ntrs.nasa.gov/api/citations/20020085330/downloads/20020085330.pdf?attachment=true#page=10)，气相标准态为 100000 Pa 的理想气体。该压力只描述标准态，不能用作 EOS 工况边界。按[同版许可](https://github.com/nasa/cea/blob/v3.3.4/LICENSE.txt)核对选段、改动和归属，物种引文另审。
- **观测。** [ThermoML 归档登记](https://data.nist.gov/rmm/records/mds2-2422)的版本 1.2.6 与归档日期 2020-09-30 分开记录。[TRC](https://www.nist.gov/mml/acmd/trc/thermoml)检查转录完整性和准确性，未作数据质量评定。引用期刊归档、格式论文和原实验，分开审查[编目与第三方内容](https://www.nist.gov/open/license)。
- **常数与身份。** 保留 SI 定义推导的 R。按 [CAS 官方说明](https://www.cas.org/training/documentation/chemical-substances/cas-rn-verified-partner-program)区分研究核对与平台功能。研究侧仅用登记号交叉核对身份。首版公开包使用自有稳定 ID，不携带 CAS 登记号，不提供 CAS 搜索。其他标识逐项审查。
- **纯物质与热容。** 分开核对软件许可、具体数据版本、引用原表及提取范围。数据库头部日期、物种计算日期和上游版本分别记录。未确定的字段不导出。
- **用途。** 原实验与编制者给出的不确定度分开审阅。归档可访问不代表已取得实验表、派生参数的再分发或商用依据。

未变更真实参数、许可标记、拟合与留出分组或生产工况。既有原表缺口按[原顺序](pr76-evidence.md#d3-原表核对顺序)跟踪。
