using RadishFlow.CapeOpen.Interop.Guids;
using RadishFlow.CapeOpen.Interop.Ole;
using RadishFlow.CapeOpen.Interop.Persistence;
using RadishFlow.CapeOpen.UnitOp.UnitOperation;

internal static partial class ContractTests
{
    private static void AssertRegistrationCategory(
        CapeOpenRegistrationDescriptor descriptor,
        string expectedName,
        string expectedCategoryId)
    {
        ContractAssert.True(
            descriptor.Categories.Any(category =>
                string.Equals(category.Name, expectedName, StringComparison.Ordinal) &&
                string.Equals(category.CategoryId, expectedCategoryId, StringComparison.OrdinalIgnoreCase)),
            $"Register descriptor should advertise {expectedName}.");
    }

    private static void AssertRegistryCategoryPlan(
        CapeOpenRegistrationDescriptor descriptor,
        string expectedCategoryId)
    {
        ContractAssert.True(
            descriptor.RegistryPlan.Any(entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith($@"\Implemented Categories\{{{expectedCategoryId}}}", StringComparison.OrdinalIgnoreCase)),
            $"Register plan should write implemented category {expectedCategoryId}.");
    }

    public static void RegistrationPlan_ExposesGuardedExecutionBoundary()
    {
        var explicitComHostPath = ResolveFrozenComHostPath();
        var explicitTypeLibraryPath = ResolveFrozenTypeLibraryPath();
        var dryRunDescriptor = CapeOpenRegistrationDescriptor.CreateUnitOperation(
            CapeOpenRegistrationAction.Register,
            CapeOpenRegistrationScope.CurrentUser,
            CapeOpenRegistrationExecutionMode.DryRun,
            explicitComHostPath,
            explicitTypeLibraryPath);

        ContractAssert.Equal(CapeOpenRegistrationExecutionMode.DryRun, dryRunDescriptor.ExecutionMode, "Dry-run descriptor should preserve execution mode.");
        ContractAssert.Equal("register-current-user-2F0E4C8F", dryRunDescriptor.RequiredConfirmToken, "Registration descriptor should expose the stable confirmation token.");
        ContractAssert.False(dryRunDescriptor.WritesRegistry, "Dry-run descriptor should not claim registry writes.");
        ContractAssert.Equal(4, dryRunDescriptor.BackupPlan.Count, "Backup plan should cover CLSID, ProgID, versioned ProgID and TypeLib roots.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry => entry.Operation == CapeOpenRegistryPlanOperation.Verify),
            "Register plan should preserve the pre-write comhost verification step.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.RegisterTypeLibrary &&
                entry.KeyPath.EndsWith(@"\TypeLib\{9D9E5F0D-5E28-4A45-9E2A-70A39D4C8D11}", StringComparison.Ordinal)),
            "Register plan should include the frozen TypeLib registration step for late-bound hosts.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry => entry.Operation == CapeOpenRegistryPlanOperation.SetValue && entry.KeyPath.Contains(@"Implemented Categories", StringComparison.Ordinal)),
            "Register plan should advertise CAPE-OPEN categories.");
        AssertRegistrationCategory(dryRunDescriptor, "CAPE-OPEN Object", CapeOpenCategoryIds.CapeOpenObject);
        AssertRegistrationCategory(dryRunDescriptor, "CAPE-OPEN Unit Operation", CapeOpenCategoryIds.UnitOperation);
        AssertRegistrationCategory(dryRunDescriptor, "CAPE-OPEN Consumes Thermodynamics", CapeOpenCategoryIds.ConsumesThermodynamics);
        AssertRegistrationCategory(dryRunDescriptor, "CAPE-OPEN Supports Thermodynamics 1.0", CapeOpenCategoryIds.SupportsThermodynamics10);
        AssertRegistrationCategory(dryRunDescriptor, "CAPE-OPEN Supports Thermodynamics 1.1", CapeOpenCategoryIds.SupportsThermodynamics11);
        AssertRegistryCategoryPlan(dryRunDescriptor, CapeOpenCategoryIds.ConsumesThermodynamics);
        AssertRegistryCategoryPlan(dryRunDescriptor, CapeOpenCategoryIds.SupportsThermodynamics10);
        AssertRegistryCategoryPlan(dryRunDescriptor, CapeOpenCategoryIds.SupportsThermodynamics11);
        ContractAssert.True(
            dryRunDescriptor.ImplementedInterfaces.Any(static implementedInterface =>
                string.Equals(implementedInterface.Name, "ICapeUnitReport", StringComparison.Ordinal) &&
                string.Equals(implementedInterface.InterfaceId, "678C099B-0093-11D2-A67D-00105A42887F", StringComparison.OrdinalIgnoreCase)),
            "Register descriptor should advertise ICapeUnitReport as an implemented activation/reporting interface.");
        ContractAssert.True(
            dryRunDescriptor.ImplementedInterfaces.Any(static implementedInterface =>
                string.Equals(implementedInterface.Name, "IPersistStreamInit", StringComparison.Ordinal) &&
                string.Equals(implementedInterface.InterfaceId, ComPersistenceInterfaceIds.IPersistStreamInit, StringComparison.OrdinalIgnoreCase)),
            "Register descriptor should advertise IPersistStreamInit as an implemented PME canvas persistence interface.");
        ContractAssert.True(
            dryRunDescriptor.ImplementedInterfaces.Any(static implementedInterface =>
                string.Equals(implementedInterface.Name, "IPersistStorage", StringComparison.Ordinal) &&
                string.Equals(implementedInterface.InterfaceId, ComPersistenceInterfaceIds.IPersistStorage, StringComparison.OrdinalIgnoreCase)),
            "Register descriptor should advertise IPersistStorage as an implemented PME canvas storage persistence interface.");
        ContractAssert.True(
            dryRunDescriptor.ImplementedInterfaces.Any(static implementedInterface =>
                string.Equals(implementedInterface.Name, "IOleObject", StringComparison.Ordinal) &&
                string.Equals(implementedInterface.InterfaceId, ComOleInterfaceIds.IOleObject, StringComparison.OrdinalIgnoreCase)),
            "Register descriptor should advertise IOleObject as an implemented PME canvas embedding interface.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                string.Equals(entry.KeyPath, @"Software\Classes\CLSID\{2F0E4C8F-7C89-4DA7-A5D3-5F8C987D6718}\InprocServer32", StringComparison.Ordinal) &&
                string.Equals(entry.ValueName, "ThreadingModel", StringComparison.Ordinal) &&
                string.Equals(entry.ValueData, "Apartment", StringComparison.Ordinal)),
            "Register plan should expose classic COM ThreadingModel metadata.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.Contains(@"\CapeDescription", StringComparison.Ordinal) &&
                string.Equals(entry.ValueName, "Name", StringComparison.Ordinal)),
            "Register plan should expose CAPE-OPEN description metadata for discovery UIs.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith(@"\Programmable", StringComparison.Ordinal) &&
                entry.ValueName is null),
            "Register plan should mark the component as programmable for legacy hosts.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith(@"\TypeLib", StringComparison.Ordinal) &&
                string.Equals(entry.ValueData, "{9D9E5F0D-5E28-4A45-9E2A-70A39D4C8D11}", StringComparison.Ordinal)),
            "Register plan should bind the CLSID tree back to the registered type library GUID.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith(@"\CurVer", StringComparison.Ordinal) &&
                string.Equals(entry.ValueData, "RadishFlow.CapeOpen.UnitOp.Mvp.1", StringComparison.Ordinal)),
            "Register plan should bind the stable ProgID to the current versioned ProgID.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith(@"RadishFlow.CapeOpen.UnitOp.Mvp\CLSID", StringComparison.Ordinal) &&
                string.Equals(entry.ValueData, "{2F0E4C8F-7C89-4DA7-A5D3-5F8C987D6718}", StringComparison.Ordinal)),
            "Register plan should write the stable ProgID CLSID mapping using the canonical braced GUID string.");
        ContractAssert.True(
            dryRunDescriptor.RegistryPlan.Any(static entry =>
                entry.Operation == CapeOpenRegistryPlanOperation.SetValue &&
                entry.KeyPath.EndsWith(@"RadishFlow.CapeOpen.UnitOp.Mvp.1\CLSID", StringComparison.Ordinal) &&
                string.Equals(entry.ValueData, "{2F0E4C8F-7C89-4DA7-A5D3-5F8C987D6718}", StringComparison.Ordinal)),
            "Register plan should write the versioned ProgID CLSID mapping using the canonical braced GUID string.");
        ContractAssert.True(
            dryRunDescriptor.PreflightChecks.Any(static check =>
                check.Status == CapeOpenPreflightCheckStatus.Pass &&
                string.Equals(check.Name, "type library identity", StringComparison.Ordinal) &&
                check.Detail.Contains("GUID/version match", StringComparison.Ordinal)),
            "Register preflight should confirm that the frozen TLB identity is ready for registration.");
        ContractAssert.True(
            dryRunDescriptor.PreflightChecks.Any(static check =>
                check.Status == CapeOpenPreflightCheckStatus.Pass &&
                string.Equals(check.Name, "comhost runtime layout", StringComparison.Ordinal)),
            "Register preflight should confirm that the resolved comhost directory contains the required .NET runtime sidecars.");

        var defaultDescriptor = CapeOpenRegistrationDescriptor.CreateUnitOperation(
            CapeOpenRegistrationAction.Register,
            CapeOpenRegistrationScope.CurrentUser,
            CapeOpenRegistrationExecutionMode.DryRun,
            null,
            null);
        ContractAssert.Contains(
            defaultDescriptor.ResolvedComHostPath,
            @"RadishFlow.CapeOpen.UnitOp\bin\",
            "Default resolver should prefer the UnitOp project output directory in repository builds.");
        ContractAssert.True(
            defaultDescriptor.PreflightChecks.Any(static check =>
                check.Status == CapeOpenPreflightCheckStatus.Pass &&
                string.Equals(check.Name, "comhost runtime layout", StringComparison.Ordinal)),
            "Default resolver should land on a comhost directory that is activation-ready for .NET COM hosting.");

        var executeDescriptor = CapeOpenRegistrationDescriptor.CreateUnitOperation(
            CapeOpenRegistrationAction.Unregister,
            CapeOpenRegistrationScope.CurrentUser,
            CapeOpenRegistrationExecutionMode.Execute,
            explicitComHostPath,
            explicitTypeLibraryPath);
        ContractAssert.True(executeDescriptor.WritesRegistry, "Execute descriptor should explicitly mark registry writes.");
        ContractAssert.Equal(5, executeDescriptor.RegistryPlan.Count, "Unregister plan should cover TypeLib API unregistration plus the four top-level registration roots.");
        ContractAssert.True(
            executeDescriptor.RegistryPlan.Any(static entry => entry.Operation == CapeOpenRegistryPlanOperation.UnregisterTypeLibrary),
            "Unregister plan should explicitly include the TypeLib unregistration step.");
        ContractAssert.Equal(
            4,
            executeDescriptor.RegistryPlan.Count(static entry => entry.Operation == CapeOpenRegistryPlanOperation.DeleteTree),
            "Unregister plan should still constrain tree deletion to the four frozen registration roots.");
    }

    public static void RegistrationExecution_RequiresMatchingConfirmToken()
    {
        var explicitComHostPath = ResolveFrozenComHostPath();
        var explicitTypeLibraryPath = ResolveFrozenTypeLibraryPath();
        var backupDirectory = Path.Combine(Path.GetTempPath(), "radishflow-registration-confirm-" + Guid.NewGuid().ToString("N"));
        var options = RegistrationOptions.Parse(
        [
            "--execute",
            "--confirm",
            "wrong-token",
            "--comhost",
            explicitComHostPath,
            "--typelib",
            explicitTypeLibraryPath,
            "--backup-dir",
            backupDirectory,
        ]);
        var descriptor = CapeOpenRegistrationDescriptor.CreateUnitOperation(
            options.Action,
            options.Scope,
            options.ExecutionMode,
            options.ComHostPath,
            options.TypeLibraryPath);

        var error = ContractAssert.Throws<InvalidOperationException>(
            () => CapeOpenRegistrationExecutor.Execute(descriptor, options),
            "Registration execution should reject a missing or mismatched confirmation token before writing.");

        ContractAssert.Contains(error.Message, descriptor.RequiredConfirmToken, "Confirmation failures should report the required token.");
        ContractAssert.False(Directory.Exists(backupDirectory), "Rejected execution should not create backup output.");
    }

    public static void RegistrationExecution_StopsOnPreflightFailure()
    {
        var missingComHostPath = Path.Combine(Path.GetTempPath(), "radishflow-registration-missing-" + Guid.NewGuid().ToString("N") + ".dll");
        var explicitTypeLibraryPath = ResolveFrozenTypeLibraryPath();
        var backupDirectory = Path.Combine(Path.GetTempPath(), "radishflow-registration-preflight-" + Guid.NewGuid().ToString("N"));
        var options = RegistrationOptions.Parse(
        [
            "--execute",
            "--confirm",
            "register-current-user-2F0E4C8F",
            "--comhost",
            missingComHostPath,
            "--typelib",
            explicitTypeLibraryPath,
            "--backup-dir",
            backupDirectory,
        ]);
        var descriptor = CapeOpenRegistrationDescriptor.CreateUnitOperation(
            options.Action,
            options.Scope,
            options.ExecutionMode,
            options.ComHostPath,
            options.TypeLibraryPath);

        ContractAssert.True(
            descriptor.PreflightChecks.Any(static check =>
                check.Status == CapeOpenPreflightCheckStatus.Fail &&
                string.Equals(check.Name, "comhost path", StringComparison.Ordinal)),
            "Execute descriptor should surface failing preflight checks before any registry write.");

        var error = ContractAssert.Throws<InvalidOperationException>(
            () => CapeOpenRegistrationExecutor.Execute(descriptor, options),
            "Registration execution should stop when preflight reports Fail.");

        ContractAssert.Contains(error.Message, "preflight failures", "Preflight-blocked execution should explain why no write happened.");
        ContractAssert.False(Directory.Exists(backupDirectory), "Preflight-blocked execution should not create backup output.");
    }

    private static string ResolveFrozenTypeLibraryPath()
    {
        var fileName = UnitOperationComIdentity.TypeLibraryFileName;
        var baseDirectory = AppContext.BaseDirectory;
        var candidates = new[]
        {
            Path.Combine(baseDirectory, fileName),
            Path.Combine(baseDirectory, "typelib", fileName),
            Path.GetFullPath(Path.Combine(baseDirectory, @"..\..\..\..\RadishFlow.CapeOpen.UnitOp\typelib", fileName)),
            Path.GetFullPath(Path.Combine(baseDirectory, @"..\..\..\..\..\RadishFlow.CapeOpen.UnitOp\typelib", fileName)),
        };

        var resolved = candidates.FirstOrDefault(File.Exists);
        return resolved
               ?? throw new InvalidOperationException(
                   $"Failed to locate frozen type library fixture `{fileName}`. Candidates: {string.Join(", ", candidates)}");
    }

    private static string ResolveFrozenComHostPath()
    {
        const string fileName = "RadishFlow.CapeOpen.UnitOp.comhost.dll";
        var baseDirectory = AppContext.BaseDirectory;
        var candidates = new[]
        {
            Path.GetFullPath(Path.Combine(baseDirectory, @"..\..\..\..\RadishFlow.CapeOpen.UnitOp\bin\Debug\net10.0", fileName)),
            Path.GetFullPath(Path.Combine(baseDirectory, @"..\..\..\..\..\RadishFlow.CapeOpen.UnitOp\bin\Debug\net10.0", fileName)),
            Path.Combine(baseDirectory, fileName),
        };

        var resolved = candidates.FirstOrDefault(static path =>
                File.Exists(path) &&
                File.Exists(Path.Combine(Path.GetDirectoryName(path)!, "RadishFlow.CapeOpen.UnitOp.runtimeconfig.json")) &&
                File.Exists(Path.Combine(Path.GetDirectoryName(path)!, "RadishFlow.CapeOpen.UnitOp.deps.json")))
            ?? candidates.FirstOrDefault(File.Exists);
        return resolved
               ?? throw new InvalidOperationException(
                   $"Failed to locate generated comhost fixture `{fileName}`. Candidates: {string.Join(", ", candidates)}");
    }
}
