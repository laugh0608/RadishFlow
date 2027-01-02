using RadishFlow.CapeOpen.Interop.Common;
using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.Interop.Guids;
using RadishFlow.CapeOpen.Interop.Ole;
using RadishFlow.CapeOpen.Interop.Parameters;
using RadishFlow.CapeOpen.Interop.Persistence;
using RadishFlow.CapeOpen.Interop.Unit;
using RadishFlow.CapeOpen.UnitOp.Placeholders;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;
using System.Reflection;
using System.Runtime.InteropServices;

internal static partial class ContractTests
{
    public static void AssemblyComIdentity_StaysAlignedWithTypeLibraryRegistration()
    {
        var unitType = typeof(RadishFlowCapeOpenUnitOperation);
        ContractAssert.Equal("RadishFlow.CapeOpen.UnitOp", unitType.Assembly.GetName().Name,
            "The managed assembly name should match the deployed UnitOp project.");
        ContractAssert.Equal(UnitOperationComIdentity.ProgId, unitType.GetCustomAttribute<ProgIdAttribute>()?.Value,
            "The COM class should use the registered ProgID independently of its managed name.");
        ContractAssert.Equal("RadishFlow.CapeOpen.UnitOp.tlb", UnitOperationComIdentity.TypeLibraryFileName,
            "The registration tool should resolve the deployed type library name.");
        ContractAssert.True(File.Exists(Path.Combine(AppContext.BaseDirectory, "typelib", UnitOperationComIdentity.TypeLibraryFileName)),
            "The UnitOp project should copy its type library alongside the managed contract tests.");
        AssertAssemblyTypeLibraryIdentity(
            unitType.Assembly,
            "UnitOp assembly should expose a stable COM type library identity.");
        AssertAssemblyTypeLibraryIdentity(
            typeof(ICapeUtilities).Assembly,
            "Interop assembly should expose the same COM type library identity used by the frozen MVP TLB.");

        AssertComInterfaceType(
            typeof(ICapeIdentification),
            ComInterfaceType.InterfaceIsDual,
            "ICapeIdentification should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeUtilities),
            ComInterfaceType.InterfaceIsDual,
            "ICapeUtilities should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeSimulationContext),
            ComInterfaceType.InterfaceIsIUnknown,
            "ICapeSimulationContext should expose the standard marker interface shape.");
        AssertComInterfaceType(
            typeof(ICapeCOSEUtilities),
            ComInterfaceType.InterfaceIsDual,
            "ICapeCOSEUtilities should expose the standard dual COSE utilities shape.");
        AssertComInterfaceType(
            typeof(ICapeDiagnostic),
            ComInterfaceType.InterfaceIsDual,
            "ICapeDiagnostic should expose the standard dual diagnostic shape.");
        AssertComInterfaceType(
            typeof(ICapeMaterialTemplateSystem),
            ComInterfaceType.InterfaceIsDual,
            "ICapeMaterialTemplateSystem should expose the standard dual material-template shape.");
        AssertComInterfaceType(
            typeof(ICapeUnit),
            ComInterfaceType.InterfaceIsDual,
            "ICapeUnit should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeUnitReport),
            ComInterfaceType.InterfaceIsDual,
            "ICapeUnitReport should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeCollection),
            ComInterfaceType.InterfaceIsDual,
            "ICapeCollection should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeParameter),
            ComInterfaceType.InterfaceIsDual,
            "ICapeParameter should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeParameterSpec),
            ComInterfaceType.InterfaceIsDual,
            "ICapeParameterSpec should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeOptionParameterSpec),
            ComInterfaceType.InterfaceIsDual,
            "ICapeOptionParameterSpec should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ICapeUnitPort),
            ComInterfaceType.InterfaceIsDual,
            "ICapeUnitPort should stay aligned with the frozen dual IDL interface.");
        AssertComInterfaceType(
            typeof(ECapeRoot),
            ComInterfaceType.InterfaceIsIDispatch,
            "ECapeRoot should expose the standard CAPE-OPEN dispatch error surface.");
        AssertComInterfaceType(
            typeof(ECapeUser),
            ComInterfaceType.InterfaceIsIDispatch,
            "ECapeUser should expose the standard CAPE-OPEN dispatch error surface.");
        AssertSimulationContextUsesRawPointer();

        AssertComDefaultInterface(
            typeof(RadishFlowCapeOpenUnitOperation),
            typeof(ICapeUtilities),
            "Unit operation COM default interface should expose ICapeUtilities as the first late-bound surface.");
        AssertComDefaultInterface(
            typeof(UnitOperationParameterCollection),
            typeof(ICapeCollection),
            "Parameter collection COM default interface should expose ICapeCollection for Count/Item late binding.");
        AssertComDefaultInterface(
            typeof(UnitOperationPortCollection),
            typeof(ICapeCollection),
            "Port collection COM default interface should expose ICapeCollection for Count/Item late binding.");
        AssertComDefaultInterface(
            typeof(UnitOperationParameterPlaceholder),
            typeof(ICapeParameter),
            "Parameter placeholder COM default interface should expose ICapeParameter for value/specification late binding.");
        AssertComDefaultInterface(
            typeof(UnitOperationParameterSpecificationPlaceholder),
            typeof(ICapeParameterSpec),
            "Parameter spec placeholder COM default interface should expose ICapeParameterSpec before type-specific spec interfaces.");
        AssertComDefaultInterface(
            typeof(UnitOperationPortPlaceholder),
            typeof(ICapeUnitPort),
            "Port placeholder COM default interface should expose ICapeUnitPort for connection late binding.");
        AssertComDefaultInterface(
            typeof(UnitOperationConnectedObjectPlaceholder),
            typeof(ICapeIdentification),
            "Connected object placeholder COM default interface should expose ICapeIdentification for connectedObject late binding.");
        AssertComDefaultInterface(
            typeof(UnitOperationSimulationContextPlaceholder),
            typeof(ICapeCOSEUtilities),
            "Simulation context placeholder COM default interface should expose ICapeCOSEUtilities for COFE context probing.");

        ContractAssert.True(
            typeof(ICapeUnitReport).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose ICapeUnitReport as an optional PME activation/reporting surface.");
        ContractAssert.True(
            typeof(ECapeRoot).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose ECapeRoot for DWSIM CAPE-OPEN exception handling compatibility.");
        ContractAssert.True(
            typeof(ECapeUser).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose ECapeUser for DWSIM CAPE-OPEN exception handling compatibility.");
        ContractAssert.True(
            typeof(ICapeOptionParameterSpec).IsAssignableFrom(typeof(UnitOperationParameterSpecificationPlaceholder)),
            "Option parameter specs should expose ICapeOptionParameterSpec for PME parameter inspectors.");
        ContractAssert.True(
            typeof(ICapeParameterSpec).IsAssignableFrom(typeof(UnitOperationParameterPlaceholder)),
            "Parameter placeholders should directly expose ICapeParameterSpec for DWSIM-style parameter enumeration.");
        ContractAssert.True(
            typeof(ICapeOptionParameterSpec).IsAssignableFrom(typeof(UnitOperationParameterPlaceholder)),
            "CAPE_OPTION parameter placeholders should directly expose ICapeOptionParameterSpec for DWSIM-style parameter enumeration.");
        ContractAssert.True(
            typeof(IPersistStreamInit).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose IPersistStreamInit for PME canvas object persistence probing.");
        ContractAssert.True(
            typeof(IPersistStorage).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose IPersistStorage for PME canvas storage persistence probing.");
        ContractAssert.True(
            typeof(IOleObject).IsAssignableFrom(typeof(RadishFlowCapeOpenUnitOperation)),
            "Unit operation should expose IOleObject for PME canvas embedding probing.");
    }

    private static void AssertComInterfaceType(Type interfaceType, ComInterfaceType expectedInterfaceType, string context)
    {
        var interfaceTypeAttribute = interfaceType
            .GetCustomAttributes(typeof(InterfaceTypeAttribute), inherit: false)
            .OfType<InterfaceTypeAttribute>()
            .SingleOrDefault();

        ContractAssert.NotNull(interfaceTypeAttribute, $"{context} Missing InterfaceType.");
        ContractAssert.Equal(expectedInterfaceType, interfaceTypeAttribute!.Value, context);
    }

    private static void AssertSimulationContextUsesRawPointer()
    {
        var utilitiesMethods = typeof(ICapeUtilities).GetMethods();
        var setter = utilitiesMethods.SingleOrDefault(static method => method.Name == "set_SimulationContext");
        var getter = utilitiesMethods.SingleOrDefault(static method => method.Name == "get_SimulationContext");
        ContractAssert.NotNull(
            setter,
            "ICapeUtilities should expose a SimulationContext setter.");
        ContractAssert.NotNull(
            getter,
            "ICapeUtilities should keep a SimulationContext getter for late-bound native PME callers.");
        ContractAssert.SequenceEqual(
            ["get_Parameters", "set_SimulationContext", "Initialize", "Terminate", "Edit", "get_SimulationContext"],
            utilitiesMethods.Select(static method => method.Name).ToArray(),
            "ICapeUtilities vtable order should match DWSIM's setter-only CAPE-OPEN PIA before exposing the COFE-compatible getter.");
        AssertMarshalAs(
            getter!.ReturnParameter,
            UnmanagedType.IDispatch,
            "ICapeUtilities.SimulationContext getter should expose an IDispatch pointer for native PME callers.");
        var setterParameter = setter!.GetParameters().Single();
        ContractAssert.Equal(
            typeof(IntPtr),
            setterParameter.ParameterType,
            "ICapeUtilities.SimulationContext setter should receive the host context as a raw pointer.");
        AssertNoMarshalAs(
            setterParameter,
            "ICapeUtilities.SimulationContext setter should remain raw to avoid DWSIM pre-method interface marshaling.");
    }

    private static void AssertMarshalAs(ParameterInfo parameter, UnmanagedType expectedType, string context)
    {
        var marshalAs = parameter
            .GetCustomAttributes(typeof(MarshalAsAttribute), inherit: false)
            .OfType<MarshalAsAttribute>()
            .SingleOrDefault();

        ContractAssert.NotNull(marshalAs, $"{context} Missing MarshalAs.");
        ContractAssert.Equal(expectedType, marshalAs!.Value, context);
    }

    private static void AssertNoMarshalAs(ParameterInfo parameter, string context)
    {
        var marshalAs = parameter
            .GetCustomAttributes(typeof(MarshalAsAttribute), inherit: false)
            .OfType<MarshalAsAttribute>()
            .SingleOrDefault();

        ContractAssert.Null(marshalAs, context);
    }

    private static void AssertComDefaultInterface(Type classType, Type expectedInterface, string context)
    {
        var defaultInterface = classType
            .GetCustomAttributes(typeof(System.Runtime.InteropServices.ComDefaultInterfaceAttribute), inherit: false)
            .OfType<System.Runtime.InteropServices.ComDefaultInterfaceAttribute>()
            .SingleOrDefault();

        ContractAssert.NotNull(defaultInterface, $"{context} Missing ComDefaultInterface.");
        ContractAssert.Equal(expectedInterface, defaultInterface!.Value, context);
    }

    private static void AssertAssemblyTypeLibraryIdentity(System.Reflection.Assembly assembly, string context)
    {
        var typeLibraryGuid = assembly.GetCustomAttributes(typeof(System.Runtime.InteropServices.GuidAttribute), inherit: false)
            .OfType<System.Runtime.InteropServices.GuidAttribute>()
            .SingleOrDefault();
        var typeLibraryVersion = assembly.GetCustomAttributes(typeof(System.Runtime.InteropServices.TypeLibVersionAttribute), inherit: false)
            .OfType<System.Runtime.InteropServices.TypeLibVersionAttribute>()
            .SingleOrDefault();

        ContractAssert.NotNull(typeLibraryGuid, $"{context} Missing GUID.");
        ContractAssert.Equal(UnitOperationComIdentity.TypeLibraryId, typeLibraryGuid!.Value, $"{context} GUID should stay aligned with Registration and IDL identity.");
        ContractAssert.NotNull(typeLibraryVersion, $"{context} Missing TypeLibVersion.");
        ContractAssert.Equal(1, typeLibraryVersion!.MajorVersion, $"{context} Major version should stay aligned with IDL version 1.0.");
        ContractAssert.Equal(0, typeLibraryVersion.MinorVersion, $"{context} Minor version should stay aligned with IDL version 1.0.");
    }
}
