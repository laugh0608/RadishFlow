# C# CAPE-OPEN 参考工程

本目录保留 CapeOpen、CapeOpen-dotNetToolkit 和 CasterUnitCore。正式适配层的热力学接口校准依据为 [ThrmIDL.cs](CapeOpen/CapeOpen/ThrmIDL.cs)。其他校准源码与历史工程的查阅方式见 [CAPE-OPEN 边界](../../../docs/capeopen/boundary.md#历史参考工程与校准源码)。

## CapeOpen

基于 CAPE-OPEN 的 C# 类库源码，不依赖 CO 官方的 CAPE-OPEN.dll 文件。

原作者为 wbarret1，仓库地址：[CapeOpen](https://github.com/wbarret1/CapeOpen)

## CapeOpen-dotNetToolkit

基于 CAPE-OPEN 的 C# 开发工具和类库，依赖于 CO 官方的 CAPE-OPEN.dll 文件。

原作者为 marcoparenzan，仓库地址：[capeopentoolkit.net](https://github.com/marcoparenzan/capeopentoolkit.net)

## CasterUnitCore

基于 CAPE-OPEN 的 C# 类库源码，依赖于 CO 官方的 CAPE-OPEN.dll 文件。

原作者为 liuboqian，仓库地址：[CasterUnitCore](https://github.com/liuboqian/CasterUnitCore)

## CapeOpen-NeqSimExcel

[Equinor 的 NeqSim Excel 与 CAPE-OPEN 工程](https://github.com/equinor/neqsimExcelCapeOpen)已归档。可查看[原目录快照](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/MyCO-CSharp/CapeOpen-NeqSimExcel)。快照保留 Excel、物性与单元操作示例，但缺少解决方案引用的五份 C# 工程文件。

## MyMixerTest

项目所有者基于 [CapeOpen](https://github.com/wbarret1/CapeOpen) 二次开发的 .NET Framework 4.8 混合器测试工程已归档。[原目录快照](https://github.com/laugh0608/RadishFlow/tree/c1583074c016eb0bf9033154e07d91ac0a71ea13/adapters/reference/MyCO-CSharp/MyMixerTest)保留本地修改的类库、混合器、注册工具和安装工程。历史安装版本为 `0.1.0520`，混合器程序集版本为 `0.1.2025.0519`。现行适配层的验证步骤见 [PME 验证手册](../../../docs/capeopen/pme-validation.md)。
