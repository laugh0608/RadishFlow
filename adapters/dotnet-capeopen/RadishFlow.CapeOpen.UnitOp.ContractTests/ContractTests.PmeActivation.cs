using RadishFlow.CapeOpen.Interop.Common;
using RadishFlow.CapeOpen.Interop.Errors;
using RadishFlow.CapeOpen.Interop.Ole;
using RadishFlow.CapeOpen.Interop.Persistence;
using RadishFlow.CapeOpen.Interop.Unit;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;
using System.Runtime.InteropServices;

internal static partial class ContractTests
{
    public static void PmeActivationProbe_ExposesStandardActivationSurface(ContractTestContext context)
    {
        var identity = (ICapeIdentification)context.UnitOperation;
        ContractAssert.Equal(UnitOperationComIdentity.DisplayName, identity.ComponentName, "Activation probe should read ICapeIdentification.ComponentName.");
        ContractAssert.Contains(identity.ComponentDescription, "CAPE-OPEN", "Activation probe should read ICapeIdentification.ComponentDescription.");

        var utilities = (ICapeUtilities)context.UnitOperation;
        utilities.set_SimulationContext(new IntPtr(1));
        var simulationContextPointer = utilities.get_SimulationContext();
        ContractAssert.True(
            simulationContextPointer != IntPtr.Zero,
            "Activation probe should return a non-null SimulationContext placeholder before a real PME context is consumed.");
        try
        {
            var simulationContextObject = Marshal.GetObjectForIUnknown(simulationContextPointer);
            ContractAssert.True(
                simulationContextObject is ICapeSimulationContext,
                "SimulationContext placeholder should support ICapeSimulationContext.");
            var coseUtilities = (ICapeCOSEUtilities)simulationContextObject;
            ContractAssert.NotNull(coseUtilities.NamedValueList, "SimulationContext placeholder should expose a NamedValueList.");
            ContractAssert.Equal(string.Empty, coseUtilities.NamedValue("FreeFORTRANchannel"), "SimulationContext placeholder should return an empty named value.");
            var diagnostic = (ICapeDiagnostic)simulationContextObject;
            diagnostic.LogMessage("activation probe");
            var materialTemplateSystem = (ICapeMaterialTemplateSystem)simulationContextObject;
            ContractAssert.NotNull(
                materialTemplateSystem.MaterialTemplates,
                "SimulationContext placeholder should expose material template names.");
        }
        finally
        {
            Marshal.Release(simulationContextPointer);
        }

        utilities.Initialize();
        ContractAssert.NotNull(utilities.Parameters, "Activation probe should read ICapeUtilities.Parameters.");
        ContractAssert.Equal(0, utilities.Edit(), "ICapeUtilities.Edit should be a successful no-op until the MVP ships a custom PME editor.");

        var capeUser = (ECapeUser)context.UnitOperation;
        ContractAssert.Equal(0, capeUser.Code, "DWSIM-compatible ECapeUser surface should be readable from the unit object.");
        ContractAssert.Equal(nameof(ICapeUtilities), capeUser.InterfaceName, "DWSIM-compatible ECapeUser surface should identify the default utility interface.");

        var unit = (ICapeUnit)context.UnitOperation;
        ContractAssert.NotNull(unit.Ports, "Activation probe should read ICapeUnit.Ports.");

        var validationMessage = string.Empty;
        ContractAssert.False(unit.Validate(ref validationMessage), "Activation probe should tolerate early Validate() before PME inputs are provided.");
        ContractAssert.Contains(validationMessage, "Required parameter", "Early activation Validate() should return a diagnostic message instead of crashing.");

        var report = (ICapeUnitReport)context.UnitOperation;
        var availableReports = report.reports as string[];
        ContractAssert.True(
            availableReports is { Length: 1 },
            "Activation probe should expose a stable report name array.");
        ContractAssert.Equal(report.selectedReport, availableReports![0], "Default selected report should be one of the advertised reports.");

        var reportContent = "stale report text";
        report.ProduceReport(ref reportContent);
        ContractAssert.Equal(context.UnitOperation.GetCalculationReportText(), reportContent, "ICapeUnitReport.ProduceReport should reuse the canonical calculation report text.");

        var capeUserInterfacePointer = IntPtr.Zero;
        var reportInterfacePointer = IntPtr.Zero;
        try
        {
            capeUserInterfacePointer = Marshal.GetComInterfaceForObject(context.UnitOperation, typeof(ECapeUser));
            ContractAssert.True(
                capeUserInterfacePointer != IntPtr.Zero,
                "COM QueryInterface for ECapeUser should succeed for DWSIM CAPE-OPEN exception handling.");

            reportInterfacePointer = Marshal.GetComInterfaceForObject(context.UnitOperation, typeof(ICapeUnitReport));
            ContractAssert.True(
                reportInterfacePointer != IntPtr.Zero,
                "COM QueryInterface for ICapeUnitReport should succeed for the unit operation.");
        }
        finally
        {
            if (capeUserInterfacePointer != IntPtr.Zero)
            {
                Marshal.Release(capeUserInterfacePointer);
            }

            if (reportInterfacePointer != IntPtr.Zero)
            {
                Marshal.Release(reportInterfacePointer);
            }
        }

        utilities.Terminate();
    }

    public static void PmePersistenceProbe_ExposesNoOpPersistStreamInit(ContractTestContext context)
    {
        var streamPersistence = (IPersistStreamInit)context.UnitOperation;
        var loadParameters = typeof(IPersistStreamInit).GetMethod(nameof(IPersistStreamInit.Load))!.GetParameters();
        var saveParameters = typeof(IPersistStreamInit).GetMethod(nameof(IPersistStreamInit.Save))!.GetParameters();
        ContractAssert.Equal(
            typeof(IntPtr),
            loadParameters[0].ParameterType,
            "IPersistStreamInit.Load should keep the raw stream pointer to avoid COM interface marshaling before the no-op method body.");
        ContractAssert.Equal(
            typeof(IntPtr),
            saveParameters[0].ParameterType,
            "IPersistStreamInit.Save should keep the raw stream pointer to avoid COM interface marshaling before the no-op method body.");

        ContractAssert.Equal(
            ComHResults.SOk,
            streamPersistence.GetClassID(out var classId),
            "IPersistStreamInit.GetClassID should return S_OK.");
        ContractAssert.Equal(
            Guid.Parse(UnitOperationComIdentity.ClassId),
            classId,
            "IPersistStreamInit.GetClassID should return the unit operation CLSID.");
        ContractAssert.Equal(
            ComHResults.SFalse,
            streamPersistence.IsDirty(),
            "IPersistStreamInit.IsDirty should report clean no-op persistence state.");
        ContractAssert.Equal(
            ComHResults.SOk,
            streamPersistence.InitNew(),
            "IPersistStreamInit.InitNew should accept PME canvas creation probing.");
        ContractAssert.Equal(
            ComHResults.SOk,
            streamPersistence.Load(IntPtr.Zero),
            "IPersistStreamInit.Load should no-op successfully for the MVP stateless persistence surface.");
        ContractAssert.Equal(
            ComHResults.SOk,
            streamPersistence.Save(IntPtr.Zero, clearDirty: true),
            "IPersistStreamInit.Save should no-op successfully for the MVP stateless persistence surface.");
        ContractAssert.Equal(
            ComHResults.SOk,
            streamPersistence.GetSizeMax(out var size),
            "IPersistStreamInit.GetSizeMax should return S_OK.");
        ContractAssert.Equal(0L, size, "IPersistStreamInit.GetSizeMax should report zero bytes for no-op persistence.");

        var storagePersistence = (IPersistStorage)context.UnitOperation;
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.GetClassID(out var storageClassId),
            "IPersistStorage.GetClassID should return S_OK.");
        ContractAssert.Equal(
            classId,
            storageClassId,
            "IPersistStorage.GetClassID should return the same unit operation CLSID.");
        ContractAssert.Equal(
            ComHResults.SFalse,
            storagePersistence.IsDirty(),
            "IPersistStorage.IsDirty should report clean no-op persistence state.");
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.InitNew(IntPtr.Zero),
            "IPersistStorage.InitNew should accept PME canvas storage creation probing.");
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.Load(IntPtr.Zero),
            "IPersistStorage.Load should no-op successfully for the MVP stateless persistence surface.");
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.Save(IntPtr.Zero, sameAsLoad: true),
            "IPersistStorage.Save should no-op successfully for the MVP stateless persistence surface.");
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.SaveCompleted(IntPtr.Zero),
            "IPersistStorage.SaveCompleted should no-op successfully for the MVP stateless persistence surface.");
        ContractAssert.Equal(
            ComHResults.SOk,
            storagePersistence.HandsOffStorage(),
            "IPersistStorage.HandsOffStorage should no-op successfully for the MVP stateless persistence surface.");

        var streamPersistenceInterfacePointer = IntPtr.Zero;
        var storagePersistenceInterfacePointer = IntPtr.Zero;
        try
        {
            streamPersistenceInterfacePointer = Marshal.GetComInterfaceForObject(context.UnitOperation, typeof(IPersistStreamInit));
            ContractAssert.True(
                streamPersistenceInterfacePointer != IntPtr.Zero,
                "COM QueryInterface for IPersistStreamInit should succeed for the unit operation.");
            storagePersistenceInterfacePointer = Marshal.GetComInterfaceForObject(context.UnitOperation, typeof(IPersistStorage));
            ContractAssert.True(
                storagePersistenceInterfacePointer != IntPtr.Zero,
                "COM QueryInterface for IPersistStorage should succeed for the unit operation.");
        }
        finally
        {
            if (streamPersistenceInterfacePointer != IntPtr.Zero)
            {
                Marshal.Release(streamPersistenceInterfacePointer);
            }

            if (storagePersistenceInterfacePointer != IntPtr.Zero)
            {
                Marshal.Release(storagePersistenceInterfacePointer);
            }
        }
    }

    public static void PmeOleObjectProbe_ExposesNoOpOleObject(ContractTestContext context)
    {
        var oleObject = (IOleObject)context.UnitOperation;

        ContractAssert.Equal(ComHResults.SOk, oleObject.SetClientSite(IntPtr.Zero), "IOleObject.SetClientSite should accept a null client site.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.GetClientSite(out var clientSite), "IOleObject.GetClientSite should return S_OK.");
        ContractAssert.Equal(IntPtr.Zero, clientSite, "IOleObject.GetClientSite should report no client site before a real container site is provided.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.SetHostNames("ContractTests", "RadishFlow Unit Operation"), "IOleObject.SetHostNames should no-op successfully.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.SetMoniker(0, IntPtr.Zero), "IOleObject.SetMoniker should no-op successfully.");
        ContractAssert.Equal(ComHResults.ENotImpl, oleObject.GetMoniker(0, 0, out var moniker), "IOleObject.GetMoniker should report no moniker.");
        ContractAssert.Equal(IntPtr.Zero, moniker, "IOleObject.GetMoniker should return a null moniker pointer.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.InitFromData(IntPtr.Zero, creation: true, reserved: 0), "IOleObject.InitFromData should no-op successfully.");
        ContractAssert.Equal(ComHResults.ENotImpl, oleObject.GetClipboardData(0, out var dataObject), "IOleObject.GetClipboardData should report no data object.");
        ContractAssert.Equal(IntPtr.Zero, dataObject, "IOleObject.GetClipboardData should return a null data object pointer.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.DoVerb(0, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero, IntPtr.Zero), "IOleObject.DoVerb should no-op successfully.");
        ContractAssert.Equal(OleConstants.OleObjectNoVerbs, oleObject.EnumVerbs(out var enumOleVerb), "IOleObject.EnumVerbs should report no verbs.");
        ContractAssert.Equal(IntPtr.Zero, enumOleVerb, "IOleObject.EnumVerbs should return a null enum pointer.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.Update(), "IOleObject.Update should no-op successfully.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.IsUpToDate(), "IOleObject.IsUpToDate should report S_OK.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.GetUserClassID(out var classId), "IOleObject.GetUserClassID should return S_OK.");
        ContractAssert.Equal(Guid.Parse(UnitOperationComIdentity.ClassId), classId, "IOleObject.GetUserClassID should return the unit operation CLSID.");

        var userType = IntPtr.Zero;
        try
        {
            ContractAssert.Equal(ComHResults.SOk, oleObject.GetUserType(0, out userType), "IOleObject.GetUserType should return S_OK.");
            ContractAssert.Equal(UnitOperationComIdentity.DisplayName, Marshal.PtrToStringUni(userType), "IOleObject.GetUserType should return the display name.");
        }
        finally
        {
            if (userType != IntPtr.Zero)
            {
                Marshal.FreeCoTaskMem(userType);
            }
        }

        var size = new OleSize(100, 200);
        ContractAssert.Equal(ComHResults.SOk, oleObject.SetExtent(1, ref size), "IOleObject.SetExtent should store the requested size.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.GetExtent(1, out var actualSize), "IOleObject.GetExtent should return S_OK.");
        ContractAssert.Equal(100, actualSize.Width, "IOleObject.GetExtent should preserve width.");
        ContractAssert.Equal(200, actualSize.Height, "IOleObject.GetExtent should preserve height.");
        ContractAssert.Equal(OleConstants.OleAdviseNotSupported, oleObject.Advise(IntPtr.Zero, out var connection), "IOleObject.Advise should report no advise support.");
        ContractAssert.Equal(0U, connection, "IOleObject.Advise should return a zero connection token.");
        ContractAssert.Equal(OleConstants.OleAdviseNotSupported, oleObject.Unadvise(0), "IOleObject.Unadvise should report no advise support.");
        ContractAssert.Equal(OleConstants.OleAdviseNotSupported, oleObject.EnumAdvise(out var enumAdvise), "IOleObject.EnumAdvise should report no advise support.");
        ContractAssert.Equal(IntPtr.Zero, enumAdvise, "IOleObject.EnumAdvise should return a null enum pointer.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.GetMiscStatus(1, out var miscStatus), "IOleObject.GetMiscStatus should return S_OK.");
        ContractAssert.Equal((uint)OleConstants.OleMiscNone, miscStatus, "IOleObject.GetMiscStatus should return no misc flags.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.SetColorScheme(IntPtr.Zero), "IOleObject.SetColorScheme should no-op successfully.");
        ContractAssert.Equal(ComHResults.SOk, oleObject.Close(0), "IOleObject.Close should no-op successfully.");

        var oleObjectPointer = IntPtr.Zero;
        try
        {
            oleObjectPointer = Marshal.GetComInterfaceForObject(context.UnitOperation, typeof(IOleObject));
            ContractAssert.True(
                oleObjectPointer != IntPtr.Zero,
                "COM QueryInterface for IOleObject should succeed for the unit operation.");
        }
        finally
        {
            if (oleObjectPointer != IntPtr.Zero)
            {
                Marshal.Release(oleObjectPointer);
            }
        }
    }
}
